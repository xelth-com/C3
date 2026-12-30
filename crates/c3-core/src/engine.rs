//! The engine contract (DESIGN §4): one attempt of one reviewer, the exact argv the plugin
//! builds for the subprocess engines, and the validated v1 reply.
//!
//! An [`Engine`] reports its [`Capabilities`] (including how it takes its prompt,
//! [`PromptDelivery`]), plans a launch for a [`Request`] ([`Engine::plan`] -> a
//! [`LaunchPlan`], a subprocess argv or an `http` request), runs a turn checked by
//! [`Engine::precheck`], and continues a conversation ([`Engine::continue_turn`]) - all
//! carried by a [`TurnRequest`] that keeps the resolved request, the ids, the [`TurnKind`]
//! and the [`Continuation`]. A turn's result is an [`AttemptOutcome`], not a bare reply, so
//! a timeout, a launch failure, a provider failure and a cancellation are first-class
//! (F02-11/F07-5).
//!
//! Subprocess engines wrap the CLIs exactly as `codex-consult.ps1` / `New-AgyArgv` /
//! `New-MuseArgv` do: codex takes the prompt on plain stdin and a `fork <thread>` /
//! `resume <thread>` subcommand *after* every exec-level option (with `-` for stdin); agy
//! takes one NDJSON `{"event":"user",...}` line on stdin and has no fork; muse takes a
//! prompt file and has no fork. The `http` engine builds one OpenAI-compatible request from
//! a reviewer pack ([`HttpPlan`], M7) and its continuation is replay (the retained pack
//! plus the prior reply).
//!
//! Ids (DESIGN §4 "Identity"): [`ConsultationId`] is one brief + one reviewer; [`AttemptId`]
//! is one engine call (a retry is a NEW attempt with the same inputs, no redraw);
//! [`ConversationId`] is the engine thread for CLI engines, or a C3-owned transcript for
//! `http`. A [`Mode::Resume`]/[`Mode::Fork`] carries the [`Lineage`] of the thread it names
//! so crossing lineages is refusable (F07-8), and a returned conversation is tagged with a
//! [`ConversationTrust`] so the runtime knows whether it may be resumed.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ledger::{ProviderFailure, Usage};
use crate::lineage::format_reviewer_lineage;

/// The engines (DESIGN §4; 0.6.0 adds `claude`). `codex` is the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineKind {
    Codex,
    Agy,
    Muse,
    /// (0.6.0, wave 29) Claude Code headless: `claude -p --output-format stream-json`, the prompt
    /// on stdin, the schema TEXT in `--json-schema`, a minted `--session-id` for a new thread.
    Claude,
    /// (C3) Grok Build CLI headless (`grok --prompt-file ... --output-format streaming-json`): a
    /// read-only reviewer turn, the schema TEXT in `--json-schema`, the thread id READ from the
    /// `end` event (never minted), resumed with `--resume`.
    Grok,
    /// (C3) Moonshot Kimi CLI headless (`kimi -p <prompt> --output-format stream-json`): a reviewer
    /// turn billed to the Kimi Code plan (managed oauth). The prompt rides in argv (`-p`), the reply
    /// is the final assistant `content` line, the schema is prompt-only (kimi has no schema flag),
    /// the session id (`session_<uuid>`) is READ from the `session.resume_hint` meta line (never
    /// minted) and resumed with `-S <id>`.
    Kimi,
    /// (C3) Mistral Vibe CLI headless (`vibe --prompt-file <path> --output streaming`): a reviewer
    /// turn billed to the Mistral Pro plan or `MISTRAL_API_KEY`. The reply is the final assistant
    /// message, token usage comes from `export.json` (`--output-dir`), and resumes use `--resume`.
    Vibe,
    /// (C3) MiniMax Code CLI headless (`mcode exec --model minimax/<id> --output-format stream-json --input -`):
    /// a reviewer turn billed to MiniMax M Plan (`mcode login` or `MINIMAX_API_KEY`). The prompt travels
    /// on stdin, schema is prompt-only, per-turn `--config` locks tools to `[read, grep, glob]`, and
    /// sessions resume with `--session <id>`.
    Mcode,
    /// (C3) ZCode GLM CLI headless (`zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --output-format stream-json -p <pointer>`):
    /// a reviewer turn billed to Z.ai GLM Coding Plan (`ZAI_API_KEY` or `~/.zcode/v2/credentials.json`).
    /// The full prompt is written to a temp file and referenced by path in `-p`, model and effort travel via
    /// ephemeral `ZCODE_PERSONAL_PROVIDER_CONFIG_FILE`, and sessions resume with `--resume <id>`.
    Zcode,
    /// (C3) Xiaomi MiMo Code CLI headless (`mimo --print-logs --log-level WARN run --format json
    /// -m c3-mimo/<model>`): a reviewer turn on the Xiaomi MiMo Token Plan through the endpoint the
    /// roster entry (or `--base-url`/`--key-env`) names. The prompt travels on stdin, the schema is
    /// prompt-only, the provider, the variants and the deny-by-default permission travel in the
    /// child's environment (`MIMOCODE_CONFIG_CONTENT`, `MIMOCODE_PERMISSION`), and sessions
    /// (`ses_*`) resume with `-s <id>`; a resumed turn's outcome is read with `mimo export`.
    Mimo,
    /// (C3) Alibaba Qwen Code CLI headless (`qwen -o stream-json --safe-mode --approval-mode plan
    /// --exclude-tools ... -m <model>`): a reviewer turn on a flat Alibaba plan, through the CLI's
    /// own sign-in (login) or the endpoint the roster entry names (endpoint). The prompt travels on
    /// stdin, the schema is prompt-only, C3's settings layer (provider, restrictions) travels as a
    /// file in C3's private qwen home, a new session gets `--session-id <uuid>` and a continuation
    /// `--resume <uuid>`.
    Qwen,
    Http,
}

/// How a reviewer receives the reply schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SchemaTransport {
    /// Codex `--output-schema` / muse `--output-schema`.
    OutputSchema,
    /// agy `--json-schema` (a native structured-output request).
    Native,
    /// The schema is described in the prompt only.
    PromptOnly,
}

/// How an engine takes its prompt (F02-8/F03-6/F04-7). codex: plain stdin; agy: one NDJSON
/// `{"event":"user","message":{"content":...}}` line on stdin
/// (`ConvertTo-AgyStdin`); muse: a `--prompt-file` (stdin is empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PromptDelivery {
    /// The prompt text is written verbatim to stdin (codex).
    Stdin,
    /// One newline-terminated NDJSON user-message line is written to stdin (agy).
    StdinNdjsonLine,
    /// The prompt is a file named in the argv; stdin is empty (muse).
    PromptFile,
}

/// What an engine can do (DESIGN §4: `capabilities()`).
#[derive(Debug, Clone)]
pub struct Capabilities {
    /// The engine keeps conversation threads (a reply can be resumed/forked).
    pub threads: bool,
    /// Forking a thread is supported (codex only).
    pub fork: bool,
    /// Resuming a thread is supported natively.
    pub resume: bool,
    /// How the prompt reaches the engine.
    pub prompt_delivery: PromptDelivery,
    /// The schema transports the engine accepts, in preference order.
    pub schema_transport: Vec<SchemaTransport>,
    /// The effort vocabulary label (`openai`, `model-tier`, `muse`, ...).
    pub effort_vocabulary: &'static str,
    /// The engine runs its reviewer in a read-only sandbox.
    pub sandbox: bool,
    /// The handoff/file prefix for this engine (`codex`, `agy`, `muse`, `http`).
    pub file_prefix: &'static str,
}

/// The capability table for an engine, from `$script:Engines` (and DESIGN §4 for `http`).
pub fn capabilities(kind: EngineKind) -> Capabilities {
    match kind {
        EngineKind::Codex => Capabilities {
            threads: true,
            fork: true,
            resume: true,
            prompt_delivery: PromptDelivery::Stdin,
            schema_transport: vec![SchemaTransport::OutputSchema, SchemaTransport::PromptOnly],
            effort_vocabulary: "openai",
            sandbox: true,
            file_prefix: "codex",
        },
        EngineKind::Agy => Capabilities {
            threads: true,
            fork: false,
            resume: true,
            prompt_delivery: PromptDelivery::StdinNdjsonLine,
            schema_transport: vec![SchemaTransport::Native, SchemaTransport::PromptOnly],
            effort_vocabulary: "model-tier",
            // agy --sandbox restricts the terminal only; the bridge's tree check enforces
            // read-only. The capability is "runs read-only" as the bridge guarantees it.
            sandbox: true,
            file_prefix: "agy",
        },
        EngineKind::Muse => Capabilities {
            threads: true,
            fork: false,
            resume: true,
            prompt_delivery: PromptDelivery::PromptFile,
            schema_transport: vec![SchemaTransport::OutputSchema, SchemaTransport::PromptOnly],
            effort_vocabulary: "muse",
            sandbox: true,
            file_prefix: "muse",
        },
        EngineKind::Claude => Capabilities {
            threads: true,
            fork: true,
            resume: true,
            prompt_delivery: PromptDelivery::Stdin,
            schema_transport: vec![SchemaTransport::Native, SchemaTransport::PromptOnly],
            effort_vocabulary: "claude",
            // --restricted --tools Read,Grep,Glob, proven by every init event; the bridge's tree
            // check fails a run that changed anything (D1).
            sandbox: true,
            file_prefix: "claudecode",
        },
        EngineKind::Grok => Capabilities {
            threads: true,
            fork: false,
            resume: true,
            prompt_delivery: PromptDelivery::PromptFile,
            schema_transport: vec![SchemaTransport::Native, SchemaTransport::PromptOnly],
            effort_vocabulary: "grok",
            // --tools read_file,list_dir,grep --disallowed-tools write,run_terminal_command,
            // use_tool,search_tool --permission-mode dontAsk --disable-web-search --no-subagents;
            // the bridge's tree check fails/warns a run that changed anything.
            sandbox: true,
            file_prefix: "grok",
        },
        EngineKind::Kimi => Capabilities {
            threads: true,
            fork: false,
            resume: true,
            // The prompt rides in argv (`-p <prompt>`); stdin stays empty, so the subprocess
            // runner is told PromptFile (write nothing to stdin) even though no file is used.
            prompt_delivery: PromptDelivery::PromptFile,
            // kimi -p has no schema flag, so the schema is described in the prompt only.
            schema_transport: vec![SchemaTransport::PromptOnly],
            // the level travels in the environment (`KIMI_MODEL_THINKING_EFFORT`), not in argv
            effort_vocabulary: "kimi",
            // kimi -p has NO tool-restriction flag (--yolo/--auto/--plan all refuse to combine with
            // --prompt), so read-only is REQUESTED in the prompt and ENFORCED by the bridge's tree
            // check: any working-tree/collab change during the run fails the run.
            sandbox: true,
            file_prefix: "kimi",
        },
        EngineKind::Vibe => Capabilities {
            threads: true,
            fork: false,
            resume: true,
            prompt_delivery: PromptDelivery::PromptFile,
            schema_transport: vec![SchemaTransport::PromptOnly],
            effort_vocabulary: "vibe",
            // (0.2.16) --enabled-tools read_file --approval-policy ask (no --trust) + the child
            // environment (MCP, connectors, sub-agents off) + throwaway worktree and tree_check.
            sandbox: true,
            file_prefix: "vibe",
        },
        EngineKind::Mcode => Capabilities {
            threads: true,
            fork: false,
            resume: true,
            prompt_delivery: PromptDelivery::Stdin,
            schema_transport: vec![SchemaTransport::PromptOnly],
            effort_vocabulary: "mcode",
            // per-turn --config restricts tools to [read, grep, glob] + --no-ptc + throwaway worktree
            // and tree_check enforcement.
            sandbox: true,
            file_prefix: "mcode",
        },
        EngineKind::Zcode => Capabilities {
            threads: true,
            fork: false,
            resume: true,
            // Full prompt rides in `prompt_file`, pointer string passed via `-p` (like kimi).
            prompt_delivery: PromptDelivery::PromptFile,
            schema_transport: vec![SchemaTransport::PromptOnly],
            effort_vocabulary: "zcode",
            // --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill + throwaway worktree
            // and tree_check enforcement.
            sandbox: true,
            file_prefix: "zcode",
        },
        EngineKind::Mimo => Capabilities {
            threads: true,
            fork: false,
            resume: true,
            prompt_delivery: PromptDelivery::Stdin,
            schema_transport: vec![SchemaTransport::PromptOnly],
            effort_vocabulary: "mimo",
            // a deny-by-default MIMOCODE_PERMISSION (read with the .env denials, glob, grep - every
            // other tool denied), the MIMOCODE_DISABLE_* isolation set (MIMOCODE_DISABLE_GIT=1:
            // nothing is written into the reviewed repository's .git) + throwaway worktree and
            // tree_check enforcement.
            sandbox: true,
            file_prefix: "mimo",
        },
        EngineKind::Qwen => Capabilities {
            threads: true,
            fork: false,
            resume: true,
            prompt_delivery: PromptDelivery::Stdin,
            schema_transport: vec![SchemaTransport::PromptOnly],
            // the effort travels in C3's settings layer (`model.reasoningEffort`), not in argv
            effort_vocabulary: "qwen",
            // --safe-mode, --approval-mode plan, --exclude-tools (every writing, executing,
            // delegating or networked tool), C3's system settings layer with folder trust on, the
            // per-turn init guard (tools, MCP servers, model, permission mode) + throwaway worktree
            // and tree_check enforcement.
            sandbox: true,
            file_prefix: "qwen",
        },
        EngineKind::Http => Capabilities {
            threads: false,
            fork: false,
            // Continuation is replay (the retained pack + the prior reply), not a native
            // thread resume; reported as unsupported.
            resume: false,
            // The http engine sends a request body, not stdin; delivery is not a CLI shape,
            // but the prompt still travels in the request, so `Stdin` is the nearest label.
            prompt_delivery: PromptDelivery::Stdin,
            schema_transport: vec![SchemaTransport::OutputSchema, SchemaTransport::PromptOnly],
            effort_vocabulary: "openai",
            // The http engine never receives tools (DESIGN §3 invariant 2).
            sandbox: false,
            file_prefix: "http",
        },
    }
}

/// A reviewer lineage key (`provider :: model [engine]`), used to refuse resuming/forking
/// across lineages (F07-8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lineage(pub String);

/// The launch mode for a CLI engine. `Resume`/`Fork` carry the [`Lineage`] of the thread so
/// a cross-lineage resume/fork is refusable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// A fresh thread.
    New,
    /// Resume a known thread on a known lineage.
    Resume { thread: String, lineage: Lineage },
    /// Fork a known thread on a known lineage (codex only).
    Fork { thread: String, lineage: Lineage },
}

/// One consultation id (one brief, one reviewer). The prompt's last line carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsultationId(pub String);

/// One attempt id (one engine call). A retry is a new [`AttemptId`] with the same inputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptId(pub String);

/// One conversation id (the engine thread for CLI engines; a C3 transcript for `http`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationId(pub String);

/// A request for one attempt. Some fields are engine-specific (documented per field).
/// (C3 0.2.5) The codex `-c` items that keep a REVIEWER apart from the operator's own Codex setup:
/// `features.plugins=false` loads none of the plugins enabled in `config.toml` (their skills - the
/// coordinator skills `c3:coordinate` and `codex-consult:coordinate` among them -, MCP servers and
/// apps), and `skills.include_instructions=false` leaves the skill list out of the reviewer's
/// instructions (the operator's own `~/.agents/skills` too). Agent roles are already off with
/// `agents.enabled=false` ([`crate::quota::SUBAGENT_OFF`]). Passed on review turns only, never on a
/// `c3 work` worker turn; an older CLI ignores a key it does not know. Proven on codex-cli 0.169.0
/// (2026-11-22, ZAI `glm-5.3-flash`, both off switches): 30 skills with both coordinate skills, 14
/// with plugins off, no skill block at all with both items. The oldest Codex CLI these keys were
/// exercised on is 0.169.0 (F10-6: `c3 maintain` keeps the CLI at or above it).
pub const REVIEW_ISOLATION: [&str; 2] = [
    "features.plugins=false",
    "skills.include_instructions=false",
];

#[derive(Debug, Clone)]
pub struct Request {
    /// The full prompt text (its last line is `Consultation id: <id>`).
    pub prompt: String,
    /// The brief file, for the record.
    pub brief_path: Option<PathBuf>,
    pub model: String,
    pub provider: String,
    /// The engine this request runs on (used for the lineage key and the fork check).
    pub engine: EngineKind,
    /// The effort value to send (already mapped to the engine's vocabulary), if any.
    pub effort: Option<String>,
    /// The run timeout, in seconds.
    pub timeout_sec: f64,
    pub mode: Mode,
    /// The sandbox label (codex: `read-only`/`workspace-write`).
    pub sandbox: String,
    /// The reply schema file, when a schema transport is used.
    pub schema_path: Option<PathBuf>,
    /// Applied `-CodexConfig` items (`key=value`); codex `-c` args, passed through verbatim.
    pub extra_config: Vec<String>,
    /// (wave 8 = plugin wave 30; C3 0.2.4) The bridge's own codex `-c` items placed right after
    /// `-m`, before the identity pins and the user's items: the sub-agent off switches
    /// ([`crate::quota::SUBAGENT_OFF`] - `features.multi_agent=false` AND `agents.enabled=false`)
    /// unless the user's `-CodexConfig` names `features.multi_agent` or `agents.enabled` (theirs
    /// wins); (C3 0.2.5) then the reviewer isolation ([`REVIEW_ISOLATION`]) minus a key the user
    /// names. Empty for every other engine.
    pub agent_config: Vec<String>,
    /// codex `-o <path>`: where the last agent message is written.
    pub output_last_message: Option<PathBuf>,
    /// muse `--prompt-file <path>`: the prompt file.
    pub prompt_file: Option<PathBuf>,
    /// muse `--max-model-steps <n>`; (0.6.0) claude `--max-turns <n>`.
    pub max_model_steps: Option<u32>,
    /// (0.6.0, wave 29, item 2) claude: the id the bridge minted for a NEW thread
    /// (`--session-id`), known before the first byte; `None` for every other engine and turn.
    pub new_thread: Option<String>,
    /// (wave 29, item 1) claude: the directories outside the repository the reviewer must read
    /// (`--add-dir`).
    pub add_dirs: Vec<String>,
}

impl Request {
    /// The reviewer lineage key for this request (`provider :: model [engine]`).
    pub fn lineage(&self) -> Lineage {
        Lineage(format_reviewer_lineage(
            &self.provider,
            &self.model,
            engine_token(self.engine),
        ))
    }
}

fn engine_token(kind: EngineKind) -> &'static str {
    match kind {
        EngineKind::Codex => "codex",
        EngineKind::Agy => "agy",
        EngineKind::Muse => "muse",
        EngineKind::Claude => "claude",
        EngineKind::Grok => "grok",
        EngineKind::Kimi => "kimi",
        EngineKind::Vibe => "vibe",
        EngineKind::Mcode => "mcode",
        EngineKind::Zcode => "zcode",
        EngineKind::Mimo => "mimo",
        EngineKind::Qwen => "qwen",
        EngineKind::Http => "http",
    }
}

/// What kind of turn this is (F02-10/F08-6): the primary attempt or one of the three
/// secondary-turn mechanisms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TurnKind {
    /// The first turn of an attempt.
    Primary,
    /// A continuation after a timeout kill.
    TimeoutContinuation,
    /// A retry after a tool was auto-denied and the first turn produced nothing.
    DenialRetry,
    /// A repair turn that converts a prose reply into the structured object.
    FormatRepair,
    /// (C3) A re-ask turn after a reviewing-purpose primary turn answered with zero tool calls:
    /// the same thread is resumed with a firm insist to read the code before answering again.
    ReadInsist,
}

/// How a continuation reaches the engine (F02-10/F04-7): a native thread resume, or - for
/// the `http` engine - replay of the retained pack plus the prior reply.
#[derive(Debug, Clone)]
pub enum Continuation {
    /// Resume the engine's own conversation thread.
    Native(ConversationId),
    /// Replay: the retained pack (by content hash) and the prior reply text.
    Replay {
        pack_hash: String,
        prior_reply: String,
    },
}

/// A request for a secondary turn or continuation. It carries the full resolved [`Request`],
/// the ids, the [`TurnKind`] and (for a continuation) the [`Continuation`], so no launch
/// setting, retry policy or replay input is dropped (F02-10).
#[derive(Debug, Clone)]
pub struct TurnRequest {
    pub request: Request,
    pub consultation: ConsultationId,
    pub attempt: AttemptId,
    pub kind: TurnKind,
    /// `None` for a primary turn; `Some` for a continuation/resume.
    pub continuation: Option<Continuation>,
}

/// The argv the engine will run: the launcher plus its arguments (the launcher is resolved
/// on PATH separately). `args` is everything after the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Argv {
    pub command: String,
    pub args: Vec<String>,
}

impl Argv {
    /// The whole argv as one display string (`codex exec --sandbox read-only ... -`).
    pub fn to_command_string(&self) -> String {
        let mut s = self.command.clone();
        for a in &self.args {
            s.push(' ');
            s.push_str(a);
        }
        s
    }
}

/// The `http` engine's plan: one OpenAI-compatible request built from a reviewer pack (M7).
/// The pack pipeline and the exact wire body land in the runtime; this carries the resolved
/// identity and prompt the request is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpPlan {
    pub provider: String,
    pub model: String,
    pub prompt: String,
    pub schema_path: Option<PathBuf>,
    pub effort: Option<String>,
}

/// What [`Engine::plan`] produces: a subprocess argv, or an `http` request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchPlan {
    Subprocess(Argv),
    Http(HttpPlan),
}

/// Whether a returned conversation id may be trusted for a resume (F02-11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationTrust {
    /// A conversation id the engine confirmed (safe to resume/fork).
    Verified(ConversationId),
    /// A candidate id observed but not confirmed (e.g. a killed turn); resume at your risk.
    Candidate(ConversationId),
    /// No conversation id at all.
    None,
}

/// One reply from an attempt.
#[derive(Debug, Clone)]
pub struct Reply {
    /// The verbatim reply text (the verified structured or the salvaged prose).
    pub raw_text: String,
    /// The parsed, validated v1 reply, when the attempt produced a valid structured object.
    pub structured: Option<StructuredReply>,
    /// The raw event stream file (`.events.jsonl`).
    pub events_path: PathBuf,
    /// Token usage, when the engine reports it.
    pub usage: Option<Usage>,
    /// Wall time in seconds.
    pub wall_seconds: f64,
    /// The conversation this reply came on, and whether it may be resumed.
    pub conversation: ConversationTrust,
}

/// The result of one attempt (F02-11/F07-5): a completed reply, a timeout with a salvaged
/// partial and the survivors it could not kill, a launch failure (with whether a child was
/// left behind), a provider failure, or a cancellation.
#[derive(Debug, Clone)]
pub enum AttemptOutcome {
    Completed(Reply),
    TimedOut {
        partial: Option<String>,
        survivors: Vec<u32>,
        conversation: ConversationTrust,
        /// The measured wall time of the killed turn (`[math]::Round(..., 1)`).
        wall_seconds: f64,
        /// (wave 27c D16, 28c D8, 28e E1/E23) What the process-tree kill could confirm; `None`
        /// when no process was killed (the http engine has none).
        kill: Option<KillCheck>,
    },
    /// (wave 26b, D10/D12) A subprocess turn the bridge stopped for a reason other than its
    /// wall-clock timeout: the stall cut (`--stall-sec`: no event for that long while the process
    /// lived) or the operator's `-Kick`. Carries the same salvage/survivors/conversation the
    /// [`TimedOut`] path does; [`StopKind`] tells them apart (a stall is stopped like a timeout —
    /// one continuation turn follows; a kick has no continuation and is class `operator`).
    Stopped {
        kind: StopKind,
        partial: Option<String>,
        survivors: Vec<u32>,
        conversation: ConversationTrust,
        wall_seconds: f64,
        /// What the process-tree kill could confirm (as [`AttemptOutcome::TimedOut`]).
        kill: Option<KillCheck>,
    },
    LaunchFailed {
        /// Whether a child process was left behind by the failed launch.
        child_exists: bool,
        message: String,
    },
    ProviderFailure {
        failure: ProviderFailure,
        /// The child's raw process exit code, for the plugin's `codex exit N` framing on a
        /// secondary (timeout-continuation / format-repair) turn. `None` when unknown.
        exit_code: Option<i32>,
    },
    Cancelled,
}

/// (wave 27c D16; 28c D8; 28e E1, E23) What a process-tree kill could confirm
/// (`Stop-ProcessTreeChecked`'s result; the pids still alive after it travel beside it as the
/// outcome's `survivors`). `confirmed` only when the root exited and every known descendant is gone
/// (and, where the children could not be enumerated, the tree-kill fallback reported the whole
/// tree terminated). A descendant whose start time could not be read is neither killed by its pid
/// nor counted as gone: it is listed in `unverified` (the kill is then "not confirmed: start time
/// of pid <n> unreadable"). `why` says why the kill is not confirmed (`""` when it is).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KillCheck {
    /// The pid of the tree's root (the process the bridge started).
    pub root_pid: u32,
    pub confirmed: bool,
    pub why: String,
    /// Descendants whose start time could not be read (`Unverified`).
    pub unverified: Vec<u32>,
    /// (wave 7b, F38-1) The kill did NOT happen: the record naming the tree could be written
    /// nowhere, so the tree was left alive as the evidence (`why` says so; the live pids travel
    /// as the outcome's `survivors`). Never set by a kill that ran.
    pub not_killed: bool,
}

impl KillCheck {
    /// A kill of `root_pid` that is confirmed (nothing left, nothing unverified).
    pub fn confirmed(root_pid: u32) -> KillCheck {
        KillCheck {
            root_pid,
            confirmed: true,
            why: String::new(),
            unverified: Vec::new(),
            not_killed: false,
        }
    }
}

/// Why a subprocess turn was stopped short of a natural exit or a wall-clock timeout
/// (`AttemptOutcome::Stopped`).
#[derive(Debug, Clone)]
pub enum StopKind {
    /// The stall cut fired: the event stream produced no event for `silent_seconds` while the
    /// process lived (with the tool-call suspension of wave 26c D3). `last_event` is the ISO time
    /// of the last event seen before the kill, `None` when none was seen.
    Stall {
        silent_seconds: i64,
        /// (wave 27c, D6) Seconds a tool call had been open at the stall kill (`0` when none).
        tool_open_seconds: i64,
        /// (wave 28b, D12) The tool call(s) open at the stall kill, `""` when none.
        open_tools: String,
        last_event: Option<String>,
    },
    /// The operator stopped the run with `-Kick`.
    Kick,
    /// (wave 8 = plugin wave 30, T15) The quota budget stopped the main turn: the 5-hour window of
    /// the run's rollout, observed during the turn, reached `-Budget` with its reset ahead.
    Budget { window: crate::quota::PrimaryWindow },
    /// (C3 0.2.4) The sub-agent guard stopped the turn: a codex run with sub-agents OFF spawned one
    /// anyway (the `-c` switch no longer bit - a CLI update). `signal` names the evidence.
    Subagent {
        signal: crate::quota::SubagentSignal,
    },
    /// (C3, qwen) An engine's stream guard refused a line of the turn's event stream (the qwen
    /// init guard: a tool, MCP server, model or permission mode C3 does not allow, or a line it
    /// could not read). The tree was killed - its survivors and kill check are the outcome's, as
    /// a timeout's are - or the child had exited already (no kill). No partial is kept and no
    /// continuation follows; the failure is class `capability`.
    Guard { reason: String },
}

// --------------------------------------------------------------------------- v1 reply schema

/// The raw, tolerant DTO of a v1 reply as it comes off the engine, before validation. It
/// accepts any string where the schema names an enum and a missing `line`; the validation
/// is the conversion to [`StructuredReply`] via [`StructuredReply::try_from`] (F02-12/F09-6).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawReply {
    #[serde(default)]
    pub schema_version: String,
    #[serde(default)]
    pub verdict: String,
    #[serde(default)]
    pub verdict_reason: String,
    #[serde(default)]
    pub reply_markdown: String,
    #[serde(default)]
    pub findings: Vec<RawFinding>,
    #[serde(default)]
    pub prior_findings: Vec<RawPriorFinding>,
    #[serde(default)]
    pub unproven: Vec<String>,
    #[serde(default)]
    pub first_run_checklist: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One finding in a raw v1 reply.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawFinding {
    #[serde(default)]
    pub severity: String,
    #[serde(default)]
    pub locations: Vec<RawLocation>,
    #[serde(default)]
    pub claim: String,
    #[serde(default)]
    pub trigger: String,
    #[serde(default)]
    pub evidence: Vec<RawEvidence>,
    #[serde(default)]
    pub verification: String,
    #[serde(default)]
    pub remedy: String,
    #[serde(default)]
    pub supersedes: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A location in a raw v1 reply finding. `line` is a double option so validation can tell a
/// *missing* `line` key (`None`) from a present `null` (`Some(None)`): the schema requires
/// the key present, value `integer | null`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawLocation {
    #[serde(default)]
    pub path: String,
    #[serde(default, deserialize_with = "deserialize_present_line")]
    pub line: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Deserialize `line` so a *present* value (including `null`) becomes `Some(..)` and an
/// *absent* key stays `None`. The value is kept as a raw JSON [`Value`] (not `i64`) so a
/// float such as `1e30` — which `ConvertFrom-Json` in the plugin parses as a whole-numbered
/// double — reaches the validator's own integer/bounds check instead of failing the parse
/// outright with a serde "expected i64" message.
fn deserialize_present_line<'de, D>(d: D) -> Result<Option<Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Value::deserialize(d)?))
}

/// `[double]::ToString()`'s default rendering for a JSON number, matching how the plugin
/// interpolates `ConvertFrom-Json`'s value into a validation error (e.g. `1e30` -> `1E+30`).
/// A large or tiny magnitude uses `E±NN` with a signed, at-least-two-digit exponent; anything
/// in the ordinary range renders as the shortest plain decimal.
fn dotnet_number_string(v: &serde_json::Number) -> String {
    if let Some(i) = v.as_i64() {
        return i.to_string();
    }
    if let Some(u) = v.as_u64() {
        return u.to_string();
    }
    let x = match v.as_f64() {
        Some(f) if f.is_finite() => f,
        _ => return v.to_string(),
    };
    let abs = x.abs();
    let use_exp = abs != 0.0 && !(1e-4..1e15).contains(&abs);
    if use_exp {
        let s = format!("{x:E}"); // e.g. "1E30", "1.5E-7"
        if let Some(idx) = s.find('E') {
            let (mant, rest) = s.split_at(idx);
            let exp = &rest[1..];
            let (sign, digits) = match exp.strip_prefix('-') {
                Some(d) => ('-', d),
                None => ('+', exp.trim_start_matches('+')),
            };
            let digits = if digits.len() < 2 {
                format!("{digits:0>2}")
            } else {
                digits.to_string()
            };
            return format!("{mant}E{sign}{digits}");
        }
        s
    } else {
        let s = format!("{x}");
        s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
    }
}

/// A piece of evidence in a raw v1 reply finding.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawEvidence {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub observation: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A prior-finding report in a raw v1 reply.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawPriorFinding {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub note: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The reviewer's verdict (closed set).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Verdict {
    Accept,
    Hold,
    Reject,
    Advise,
}

impl Verdict {
    fn parse(s: &str) -> Option<Verdict> {
        match s {
            "ACCEPT" => Some(Verdict::Accept),
            "HOLD" => Some(Verdict::Hold),
            "REJECT" => Some(Verdict::Reject),
            "ADVISE" => Some(Verdict::Advise),
            _ => None,
        }
    }
}

/// A finding's severity (closed set).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Blocker,
    Major,
    Minor,
    Note,
}

impl Severity {
    fn parse(s: &str) -> Option<Severity> {
        match s {
            "blocker" => Some(Severity::Blocker),
            "major" => Some(Severity::Major),
            "minor" => Some(Severity::Minor),
            "note" => Some(Severity::Note),
            _ => None,
        }
    }
}

/// A piece of evidence's kind (closed set).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EvidenceKind {
    ReadCode,
    RanCommand,
    Inferred,
    Assumed,
}

impl EvidenceKind {
    fn parse(s: &str) -> Option<EvidenceKind> {
        match s {
            "read-code" => Some(EvidenceKind::ReadCode),
            "ran-command" => Some(EvidenceKind::RanCommand),
            "inferred" => Some(EvidenceKind::Inferred),
            "assumed" => Some(EvidenceKind::Assumed),
            _ => None,
        }
    }
}

/// A prior finding's reported status (closed set).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PriorStatus {
    Fixed,
    StillOpen,
    NotChecked,
    UnknownId,
}

impl PriorStatus {
    fn parse(s: &str) -> Option<PriorStatus> {
        match s {
            "fixed" => Some(PriorStatus::Fixed),
            "still-open" => Some(PriorStatus::StillOpen),
            "not-checked" => Some(PriorStatus::NotChecked),
            "unknown-id" => Some(PriorStatus::UnknownId),
            _ => None,
        }
    }
}

/// A validated v1 reply object (closed enums, `line` present). Produced by
/// [`StructuredReply::try_from`]; it never carries an out-of-set token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuredReply {
    pub verdict: Verdict,
    pub verdict_reason: String,
    pub reply_markdown: String,
    pub findings: Vec<ReplyFinding>,
    pub prior_findings: Vec<ReplyPriorFinding>,
    pub unproven: Vec<String>,
    pub first_run_checklist: Vec<String>,
}

/// One validated finding in a v1 reply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyFinding {
    pub severity: Severity,
    pub locations: Vec<ReplyLocation>,
    pub claim: String,
    pub trigger: String,
    pub evidence: Vec<ReplyEvidence>,
    pub verification: String,
    pub remedy: String,
    pub supersedes: Vec<String>,
}

/// A validated location; `line` is present (the key was there), value `Some`/`None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyLocation {
    pub path: String,
    pub line: Option<i64>,
}

/// A validated piece of evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyEvidence {
    pub kind: EvidenceKind,
    pub reference: String,
    pub observation: String,
}

/// A validated prior-finding report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyPriorFinding {
    pub id: String,
    pub status: PriorStatus,
    pub note: String,
}

/// Why a [`RawReply`] failed validation into a [`StructuredReply`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyValidationError {
    /// `schema_version` was not `"1"` (checked first).
    BadSchemaVersion(String),
    BadVerdict(String),
    /// A finding at `index` had an out-of-set severity.
    BadSeverity {
        finding: usize,
        value: String,
    },
    /// A finding's evidence at `index` had an out-of-set kind.
    BadEvidenceKind {
        finding: usize,
        evidence: usize,
        value: String,
    },
    /// A finding's location at `index` had no `line` key (the schema requires it present).
    LocationMissingLine {
        finding: usize,
        location: usize,
    },
    /// A finding's location `line` was present but not an integer (nor null).
    LocationLineNotInteger {
        finding: usize,
        location: usize,
        value: String,
    },
    /// A finding's location `line` was an integer outside `1..2147483647`.
    LocationLineOutOfRange {
        finding: usize,
        location: usize,
        value: String,
    },
    /// A prior-finding report had an out-of-set status.
    BadPriorStatus {
        index: usize,
        value: String,
    },
}

impl std::fmt::Display for ReplyValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReplyValidationError::BadSchemaVersion(v) => {
                write!(f, "schema_version must be \"1\", got {v:?}")
            }
            ReplyValidationError::BadVerdict(v) => write!(f, "verdict {v:?} is not one of ACCEPT/HOLD/REJECT/ADVISE"),
            ReplyValidationError::BadSeverity { finding, value } => {
                write!(f, "findings[{finding}].severity {value:?} is not one of blocker/major/minor/note")
            }
            ReplyValidationError::BadEvidenceKind { finding, evidence, value } => write!(
                f,
                "findings[{finding}].evidence[{evidence}].kind {value:?} is not one of read-code/ran-command/inferred/assumed"
            ),
            ReplyValidationError::LocationMissingLine { finding, location } => write!(
                f,
                "findings[{finding}].locations[{location}] is missing the required `line` key"
            ),
            ReplyValidationError::LocationLineNotInteger { finding, location, value } => write!(
                f,
                "findings[{finding}].locations[{location}].line '{value}' is not an integer or null"
            ),
            ReplyValidationError::LocationLineOutOfRange { finding, location, value } => write!(
                f,
                "findings[{finding}].locations[{location}].line '{value}' is outside 1..2147483647"
            ),
            ReplyValidationError::BadPriorStatus { index, value } => write!(
                f,
                "prior_findings[{index}].status {value:?} is not one of fixed/still-open/not-checked/unknown-id"
            ),
        }
    }
}

impl std::error::Error for ReplyValidationError {}

impl TryFrom<RawReply> for StructuredReply {
    type Error = ReplyValidationError;

    fn try_from(raw: RawReply) -> Result<Self, Self::Error> {
        // schema_version first, as the schema lists it first and it gates everything.
        if raw.schema_version != "1" {
            return Err(ReplyValidationError::BadSchemaVersion(raw.schema_version));
        }
        let verdict = Verdict::parse(&raw.verdict)
            .ok_or_else(|| ReplyValidationError::BadVerdict(raw.verdict.clone()))?;
        let mut findings = Vec::with_capacity(raw.findings.len());
        for (fi, rf) in raw.findings.into_iter().enumerate() {
            let severity =
                Severity::parse(&rf.severity).ok_or_else(|| ReplyValidationError::BadSeverity {
                    finding: fi,
                    value: rf.severity.clone(),
                })?;
            let mut locations = Vec::with_capacity(rf.locations.len());
            for (li, rl) in rf.locations.into_iter().enumerate() {
                let raw_line = rl.line.ok_or(ReplyValidationError::LocationMissingLine {
                    finding: fi,
                    location: li,
                })?;
                // A present `line` is `integer | null`; a whole-numbered JSON float (e.g. `1e30`)
                // is accepted as an integer and bounds-checked, matching the plugin's
                // `Test-IsJsonInteger` + `1..2147483647` check.
                let line: Option<i64> = match raw_line {
                    Value::Null => None,
                    Value::Number(n) => {
                        // A whole number, as an integer or an integer-valued float (`1e30`).
                        let whole: Option<f64> = if let Some(i) = n.as_i64() {
                            Some(i as f64)
                        } else if let Some(f) = n.as_f64() {
                            (f.is_finite() && f.fract() == 0.0).then_some(f)
                        } else {
                            None
                        };
                        match whole {
                            None => {
                                return Err(ReplyValidationError::LocationLineNotInteger {
                                    finding: fi,
                                    location: li,
                                    value: dotnet_number_string(&n),
                                })
                            }
                            Some(x) if (1.0..=2_147_483_647.0).contains(&x) => Some(x as i64),
                            Some(_) => {
                                return Err(ReplyValidationError::LocationLineOutOfRange {
                                    finding: fi,
                                    location: li,
                                    value: dotnet_number_string(&n),
                                })
                            }
                        }
                    }
                    other => {
                        return Err(ReplyValidationError::LocationLineNotInteger {
                            finding: fi,
                            location: li,
                            value: match &other {
                                Value::String(s) => s.clone(),
                                _ => other.to_string(),
                            },
                        })
                    }
                };
                locations.push(ReplyLocation {
                    path: rl.path,
                    line,
                });
            }
            let mut evidence = Vec::with_capacity(rf.evidence.len());
            for (ei, re) in rf.evidence.into_iter().enumerate() {
                let kind = EvidenceKind::parse(&re.kind).ok_or_else(|| {
                    ReplyValidationError::BadEvidenceKind {
                        finding: fi,
                        evidence: ei,
                        value: re.kind.clone(),
                    }
                })?;
                evidence.push(ReplyEvidence {
                    kind,
                    reference: re.reference,
                    observation: re.observation,
                });
            }
            findings.push(ReplyFinding {
                severity,
                locations,
                claim: rf.claim,
                trigger: rf.trigger,
                evidence,
                verification: rf.verification,
                remedy: rf.remedy,
                supersedes: rf.supersedes,
            });
        }
        let mut prior = Vec::with_capacity(raw.prior_findings.len());
        for (pi, rp) in raw.prior_findings.into_iter().enumerate() {
            let status = PriorStatus::parse(&rp.status).ok_or_else(|| {
                ReplyValidationError::BadPriorStatus {
                    index: pi,
                    value: rp.status.clone(),
                }
            })?;
            prior.push(ReplyPriorFinding {
                id: rp.id,
                status,
                note: rp.note,
            });
        }
        Ok(StructuredReply {
            verdict,
            verdict_reason: raw.verdict_reason,
            reply_markdown: raw.reply_markdown,
            findings,
            prior_findings: prior,
            unproven: raw.unproven,
            first_run_checklist: raw.first_run_checklist,
        })
    }
}

// --------------------------------------------------------------------------- the trait

/// What can go wrong planning or running an attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// A required field for this engine's argv was missing.
    MissingField(&'static str),
    /// This engine does not support the requested mode (e.g. agy/muse fork).
    UnsupportedMode {
        engine: EngineKind,
        mode: &'static str,
    },
    /// A resume/fork was asked across lineages (`requested` names the thread's lineage).
    LineageMismatch { thread: Lineage, request: Lineage },
    /// A pre-launch guard refused the turn (e.g. muse per-token billing risk).
    Precheck(String),
    /// `SubprocessEngine` only *plans* launches; running a turn lives in the c3 crate's
    /// per-engine adapters (codex/agy/muse/claude/http), not in the core plan engine.
    PlanOnly,
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::MissingField(name) => write!(f, "missing field for argv: {name}"),
            EngineError::UnsupportedMode { engine, mode } => write!(
                f,
                "the {} engine has no {mode}; use -Mode resume or new",
                engine_token(*engine)
            ),
            EngineError::LineageMismatch { thread, request } => write!(
                f,
                "refusing to cross lineages: the thread is {} but this request is {}",
                thread.0, request.0
            ),
            EngineError::Precheck(msg) => write!(f, "{msg}"),
            EngineError::PlanOnly => write!(
                f,
                "this engine only plans launches; turn execution lives in the c3 crate's adapters"
            ),
        }
    }
}

impl std::error::Error for EngineError {}

/// (C3) The largest kimi argv prompt the bridge will launch: the pointer is short, so this only
/// guards a pathological composed value (a clear capability refusal, never a silent truncation).
pub const KIMI_MAX_ARGV_PROMPT: usize = 30_000;

/// (C3) The `--title` of a mimo turn: `c3-<consultation id>` from the prompt's last
/// `Consultation id: <id>` (kept to letters, digits, `.`, `_` and `-`; at most 64 characters), else
/// `c3-review`. The runtime adapter finds a turn whose stdout came back empty by this title.
pub fn mimo_title(prompt: &str) -> String {
    let id: String = prompt
        .rfind("Consultation id: ")
        .map(|i| &prompt[i + "Consultation id: ".len()..])
        .unwrap_or("")
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(64)
        .collect();
    let id = id.trim_end_matches('.');
    if id.is_empty() {
        "c3-review".to_string()
    } else {
        format!("c3-{id}")
    }
}

/// (C3) The short pointer text kimi receives in argv (`-p`), naming the absolute path of the
/// prompt file that holds the full brief. `resume` adds a one-line continuation note (a
/// format-repair / timeout-continuation turn names its own per-turn prompt file).
pub fn kimi_pointer_prompt(brief_abs: &str, resume: bool) -> String {
    let mut p = format!(
        "Your brief is the file {brief_abs}. Read it completely first, then follow it; answer in the format it requires."
    );
    if resume {
        p.push_str(" This continues our existing session; re-read that file and follow it.");
    }
    p
}

/// Muse would bill the subscription per token if one of these API-key variables is set; the
/// launch guard refuses (`Get-MuseLaunchBlock`, `codex-consult-common.ps1:3838`).
pub const MUSE_API_KEY_VARS: [&str; 2] = ["META_API_KEY", "MODEL_API_KEY"];

/// (C3) Grok would bill the xAI API per token - instead of the SuperGrok subscription (the
/// grok.com oauth sign-in) - if one of these variables is set in the child's environment; the grok
/// adapter STRIPS them from the child unless the operator opts in with `C3_GROK_ALLOW_API_KEY=1`.
pub const GROK_API_KEY_VARS: [&str; 2] = ["XAI_API_KEY", "GROK_CODE_XAI_API_KEY"];

/// (C3) The operator's opt-in to let a grok child keep an xAI API key (and bill it per token):
/// `C3_GROK_ALLOW_API_KEY=1`. Off by default, so the subscription route is the norm.
pub const GROK_ALLOW_API_KEY_VAR: &str = "C3_GROK_ALLOW_API_KEY";

/// One attempt of one reviewer (DESIGN §4).
pub trait Engine {
    /// The engine's capabilities.
    fn capabilities(&self) -> Capabilities;

    /// The exact launch the plugin builds for `request`: a subprocess argv, or an `http`
    /// request. Refuses an unsupported mode and a cross-lineage resume/fork.
    fn plan(&self, request: &Request) -> Result<LaunchPlan, EngineError>;

    /// A guard run before EVERY launch (`precheck`): the muse per-token-billing/oauth guard
    /// lives here (F02-8 area). codex/agy have none.
    fn precheck(&self, turn: &TurnRequest) -> Result<(), EngineError>;

    /// Run one turn. Implemented in M2b (subprocess launch, event reader, reply ingestion,
    /// format repair). Signature only.
    fn run(&self, turn: &TurnRequest) -> Result<AttemptOutcome, EngineError>;

    /// Continue a conversation (codex/agy/muse resume; `http` replay). Implemented in M2b.
    /// Signature only.
    fn continue_turn(&self, turn: &TurnRequest) -> Result<AttemptOutcome, EngineError>;
}

/// A subprocess engine (codex, agy or muse). Its [`Engine::plan`] reproduces the plugin's
/// argv byte for byte; [`Engine::run`]/[`Engine::continue_turn`] are not implemented here
/// (they return [`EngineError::PlanOnly`]) - turn execution lives in the c3 crate's adapters.
#[derive(Debug, Clone)]
pub struct SubprocessEngine {
    pub kind: EngineKind,
}

/// A TOML basic string: wrap in `"`, escaping `\`, `"` and control characters, so an
/// interpolated `-c key="<value>"` cannot be broken by a quote or backslash in the value
/// (F02-17). Returns the value *with* its surrounding quotes.
pub fn toml_basic_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{0C}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl SubprocessEngine {
    pub fn new(kind: EngineKind) -> Self {
        SubprocessEngine { kind }
    }

    /// Refuse a resume/fork whose thread lineage differs from the request's (F07-8).
    fn check_lineage(&self, r: &Request) -> Result<(), EngineError> {
        let want = r.lineage();
        match &r.mode {
            Mode::New => Ok(()),
            Mode::Resume { lineage, .. } | Mode::Fork { lineage, .. } => {
                if *lineage != want {
                    Err(EngineError::LineageMismatch {
                        thread: lineage.clone(),
                        request: want,
                    })
                } else {
                    Ok(())
                }
            }
        }
    }

    fn plan_codex(&self, r: &Request) -> Result<Argv, EngineError> {
        // codex exec --sandbox <s> --color never --json [-m <model>]
        //   -c model_reasoning_effort="<e>" [-c model_provider="<p>"] [-c <extra>...]
        //   -o <tmp> [--output-schema <schema>] [fork|resume <thread>] -
        // Every exec-level option precedes the fork|resume subcommand; `-` is stdin.
        let mut a: Vec<String> = vec![
            "exec".into(),
            "--sandbox".into(),
            r.sandbox.clone(),
            "--color".into(),
            "never".into(),
            "--json".into(),
        ];
        if !r.model.is_empty() {
            a.push("-m".into());
            a.push(r.model.clone());
        }
        // (wave 8 = plugin wave 30) the sub-agent switch right after the model, before the identity
        // pins and the user's own -c items (which stay last before -o)
        for item in &r.agent_config {
            a.push("-c".into());
            a.push(item.clone());
        }
        if let Some(e) = &r.effort {
            a.push("-c".into());
            a.push(format!("model_reasoning_effort={}", toml_basic_string(e)));
        }
        if !r.provider.is_empty() {
            a.push("-c".into());
            a.push(format!("model_provider={}", toml_basic_string(&r.provider)));
        }
        for item in &r.extra_config {
            a.push("-c".into());
            a.push(item.clone());
        }
        if let Some(o) = &r.output_last_message {
            a.push("-o".into());
            a.push(o.to_string_lossy().into_owned());
        }
        if let Some(s) = &r.schema_path {
            a.push("--output-schema".into());
            a.push(s.to_string_lossy().into_owned());
        }
        match &r.mode {
            Mode::New => {}
            Mode::Resume { thread, .. } => {
                a.push("resume".into());
                a.push(thread.clone());
            }
            Mode::Fork { thread, .. } => {
                // The plugin pushes @('fork', $parentThread) (codex-consult.ps1:2462); the
                // parent thread id must not be dropped (F03-1/F04-6/F08-5/F09-1).
                a.push("fork".into());
                a.push(thread.clone());
            }
        }
        a.push("-".into());
        Ok(Argv {
            command: "codex".into(),
            args: a,
        })
    }

    fn plan_agy(&self, r: &Request) -> Result<Argv, EngineError> {
        if let Mode::Fork { .. } = r.mode {
            return Err(EngineError::UnsupportedMode {
                engine: EngineKind::Agy,
                mode: "fork",
            });
        }
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        let mut a: Vec<String> = vec![
            "-p=".into(),
            "--input-format".into(),
            "stream-json".into(),
            "--output-format".into(),
            "stream-json".into(),
            "--model".into(),
            r.model.clone(),
        ];
        if let Some(s) = &r.schema_path {
            a.push("--json-schema".into());
            a.push(s.to_string_lossy().into_owned());
        }
        a.push("--print-timeout".into());
        a.push("0".into());
        a.push("--sandbox".into());
        a.push("--disable-slash-commands".into());
        if let Mode::Resume { thread, .. } = &r.mode {
            a.push("--conversation".into());
            a.push(thread.clone());
        }
        if let Some(e) = &r.effort {
            a.push("--effort".into());
            a.push(e.clone());
        }
        Ok(Argv {
            command: "agy".into(),
            args: a,
        })
    }

    fn plan_muse(&self, r: &Request) -> Result<Argv, EngineError> {
        if let Mode::Fork { .. } = r.mode {
            return Err(EngineError::UnsupportedMode {
                engine: EngineKind::Muse,
                mode: "fork",
            });
        }
        let prompt_file = r
            .prompt_file
            .as_ref()
            .ok_or(EngineError::MissingField("prompt_file"))?;
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        let mut a: Vec<String> = vec![
            "exec".into(),
            "--json".into(),
            "--prompt-file".into(),
            prompt_file.to_string_lossy().into_owned(),
        ];
        if let Some(s) = &r.schema_path {
            a.push("--output-schema".into());
            a.push(s.to_string_lossy().into_owned());
        }
        a.push("--model".into());
        a.push(r.model.clone());
        if let Some(e) = &r.effort {
            if !e.trim().is_empty() {
                a.push("--reasoning-effort".into());
                a.push(e.clone());
            }
        }
        a.push("--no-foreign-personal-context".into());
        a.push("--disable-web-tools".into());
        a.push("--disable-write".into());
        a.push("--disable-shell".into());
        a.push("--approval-mode".into());
        a.push("never".into());
        if let Some(n) = r.max_model_steps {
            if n > 0 {
                a.push("--max-model-steps".into());
                a.push(n.to_string());
            }
        }
        if let Mode::Resume { thread, .. } = &r.mode {
            a.push("--session-id".into());
            a.push(thread.clone());
        }
        Ok(Argv {
            command: "muse".into(),
            args: a,
        })
    }

    /// (0.6.0, wave 29) `Get-ClaudeArgs`: the read-only, restricted print-mode turn - the model,
    /// `--effort`, the schema TEXT (`--json-schema`, read from `schema_path`), `--max-turns`,
    /// `--add-dir`, then the session: `--session-id <minted>` (new), `--resume <t>` (resume),
    /// `--resume <p> --fork-session` (fork).
    fn plan_claude(&self, r: &Request) -> Result<Argv, EngineError> {
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        let (thread, fork) = match &r.mode {
            Mode::New => (String::new(), false),
            Mode::Resume { thread, .. } => (thread.clone(), false),
            Mode::Fork { thread, .. } => (thread.clone(), true),
        };
        let args = crate::claude::claude_args(&crate::claude::ClaudeArgs {
            model: r.model.clone(),
            effort: r.effort.clone(),
            schema_text: r
                .schema_path
                .as_ref()
                .map(|p| crate::claude::schema_text_of_file(p)),
            max_turns: r.max_model_steps.unwrap_or(0),
            add_dirs: r.add_dirs.clone(),
            thread,
            fork,
            new_thread: r.new_thread.clone().unwrap_or_default(),
        });
        Ok(Argv {
            command: "claude".into(),
            args,
        })
    }

    /// (C3) `New-GrokArgv`: a read-only, single-turn grok reviewer turn - the prompt via
    /// `--prompt-file` (stdin empty, like muse), `--output-format streaming-json`, the schema TEXT
    /// in `--json-schema` (read from `schema_path`, like claude), `-m <model>`,
    /// `--reasoning-effort`, the read-only tool allowlist with the MCP gateways (`use_tool`,
    /// `search_tool`) and the write/shell tools explicitly disallowed, `--permission-mode dontAsk`,
    /// `--no-subagents`, `--max-turns`, then `--resume <thread>` for a continuation. No fork.
    fn plan_grok(&self, r: &Request) -> Result<Argv, EngineError> {
        if let Mode::Fork { .. } = r.mode {
            return Err(EngineError::UnsupportedMode {
                engine: EngineKind::Grok,
                mode: "fork",
            });
        }
        let prompt_file = r
            .prompt_file
            .as_ref()
            .ok_or(EngineError::MissingField("prompt_file"))?;
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        let mut a: Vec<String> = vec![
            "--prompt-file".into(),
            prompt_file.to_string_lossy().into_owned(),
            "--output-format".into(),
            "streaming-json".into(),
        ];
        if let Some(s) = &r.schema_path {
            a.push("--json-schema".into());
            a.push(crate::claude::schema_text_of_file(s));
        }
        a.push("-m".into());
        a.push(r.model.clone());
        if let Some(e) = &r.effort {
            if !e.trim().is_empty() {
                a.push("--reasoning-effort".into());
                a.push(e.clone());
            }
        }
        a.push("--disable-web-search".into());
        a.push("--tools".into());
        a.push("read_file,list_dir,grep".into());
        a.push("--disallowed-tools".into());
        a.push("use_tool,search_tool,write,run_terminal_command".into());
        a.push("--permission-mode".into());
        a.push("dontAsk".into());
        a.push("--no-subagents".into());
        if let Some(n) = r.max_model_steps {
            if n > 0 {
                a.push("--max-turns".into());
                a.push(n.to_string());
            }
        }
        if let Mode::Resume { thread, .. } = &r.mode {
            a.push("--resume".into());
            a.push(thread.clone());
        }
        Ok(Argv {
            command: "grok".into(),
            args: a,
        })
    }

    /// (C3) `New-KimiArgv`: a Moonshot Kimi CLI reviewer turn. The full assembled prompt is written
    /// to `prompt_file` (the orchestrator does this for a `prompt_by_file` engine); the argv carries
    /// only a SHORT POINTER to that file's absolute path (`-p "Your brief is the file <abs>. Read it
    /// completely first, then follow it; answer in the format it requires."`), which keeps a large
    /// review prompt off the Windows command line. Then `--output-format stream-json`, `-m <model>`,
    /// and `-S <thread>` for a continuation (the pointer then names the per-turn repair prompt file).
    /// kimi -p has no schema flag (prompt-only schema), no effort flag (the engine passes the level
    /// in the child's environment, `KIMI_MODEL_THINKING_EFFORT`) and no tool-restriction flag (read-only is enforced by the bridge's
    /// worktree isolation and tree check). No fork.
    fn plan_kimi(&self, r: &Request) -> Result<Argv, EngineError> {
        if let Mode::Fork { .. } = r.mode {
            return Err(EngineError::UnsupportedMode {
                engine: EngineKind::Kimi,
                mode: "fork",
            });
        }
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        let prompt_file = r
            .prompt_file
            .as_ref()
            .ok_or(EngineError::MissingField("prompt_file"))?;
        let resume = matches!(r.mode, Mode::Resume { .. });
        let pointer = kimi_pointer_prompt(&prompt_file.to_string_lossy(), resume);
        let mut a: Vec<String> = vec![
            "-p".into(),
            pointer,
            "--output-format".into(),
            "stream-json".into(),
            "-m".into(),
            r.model.clone(),
        ];
        if let Mode::Resume { thread, .. } = &r.mode {
            a.push("-S".into());
            a.push(thread.clone());
        }
        Ok(Argv {
            command: "kimi".into(),
            args: a,
        })
    }

    /// (C3 0.2.16) The only tools a Mistral Vibe reviewer turn is given (`--enabled-tools`, an
    /// allow list: in headless mode Vibe 3.2.1 denies every builtin the list does not name).
    /// `read_file` reads a file and, given a directory, lists its entries; Vibe 3.2.1 has no
    /// separate search tool (its search runs through `bash`, which stays denied). No shell,
    /// write/edit, web, sub-agent, MCP, skill or ask-user tool.
    pub const VIBE_ENABLED_TOOLS: [&'static str; 1] = ["read_file"];

    /// (C3) Build argv for a Mistral Vibe CLI headless reviewer turn:
    /// `vibe --prompt-file <path> --output streaming --approval-policy ask --enabled-tools read_file`.
    /// (0.2.16) The tools are an allow list ([`Self::VIBE_ENABLED_TOOLS`]); `--approval-policy ask`
    /// (never `--auto-approve`, which also overrides the operator's `default_approval_policy`)
    /// keeps Vibe's per-call resolver in force, and a headless run denies every call that would
    /// need an approval (a read outside the worktree, a sensitive file such as `.env`). There is no
    /// `--trust`: the reviewed revision's `.vibe/` (config, hooks, tools, plugins) is ignored.
    /// On `Mode::New` only, passes `--model` and `--thinking`; on `Mode::Resume`, passes
    /// `--resume <thread>`. The runtime engine adapter appends `--output-dir <dir>` per turn to
    /// collect `export.json` token usage and gives the child its environment (MCP, connectors,
    /// sub-agents and background processes off). No fork.
    fn plan_vibe(&self, r: &Request) -> Result<Argv, EngineError> {
        if let Mode::Fork { .. } = r.mode {
            return Err(EngineError::UnsupportedMode {
                engine: EngineKind::Vibe,
                mode: "fork",
            });
        }
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        let prompt_file = r
            .prompt_file
            .as_ref()
            .ok_or(EngineError::MissingField("prompt_file"))?;
        let mut a: Vec<String> = vec![
            "--prompt-file".into(),
            prompt_file.to_string_lossy().into_owned(),
            "--output".into(),
            "streaming".into(),
            "--approval-policy".into(),
            "ask".into(),
        ];
        for tool in Self::VIBE_ENABLED_TOOLS {
            a.push("--enabled-tools".into());
            a.push(tool.into());
        }
        match &r.mode {
            Mode::New => {
                a.push("--model".into());
                a.push(r.model.clone());
                if let Some(e) = &r.effort {
                    if !e.trim().is_empty() {
                        a.push("--thinking".into());
                        a.push(e.clone());
                    }
                }
            }
            Mode::Resume { thread, .. } => {
                a.push("--resume".into());
                a.push(thread.clone());
            }
            Mode::Fork { .. } => unreachable!(),
        }
        if let Some(n) = r.max_model_steps {
            if n > 0 {
                a.push("--max-turns".into());
                a.push(n.to_string());
            }
        }
        Ok(Argv {
            command: "vibe".into(),
            args: a,
        })
    }

    /// (C3) Build argv for a MiniMax Code CLI (`mcode exec`) headless reviewer turn:
    /// `mcode exec --model <provider/model> [--effort <v>] [--session <thread>] --permission smart --no-ptc --output-format stream-json --input -`.
    /// If `r.model` contains `/`, it is passed verbatim; otherwise it is normalized to `minimax/<model>`.
    /// The runtime engine adapter appends `--cwd <dir>` and `--config <temp-yaml>`. No fork.
    fn plan_mcode(&self, r: &Request) -> Result<Argv, EngineError> {
        if let Mode::Fork { .. } = r.mode {
            return Err(EngineError::UnsupportedMode {
                engine: EngineKind::Mcode,
                mode: "fork",
            });
        }
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        let model_arg = if r.model.contains('/') {
            r.model.clone()
        } else {
            format!("minimax/{}", r.model)
        };
        let mut a: Vec<String> = vec!["exec".into(), "--model".into(), model_arg];
        if let Some(e) = &r.effort {
            if !e.trim().is_empty() {
                a.push("--effort".into());
                a.push(e.clone());
            }
        }
        if let Mode::Resume { thread, .. } = &r.mode {
            a.push("--session".into());
            a.push(thread.clone());
        }
        a.extend([
            "--permission".into(),
            "smart".into(),
            "--no-ptc".into(),
            "--output-format".into(),
            "stream-json".into(),
            "--input".into(),
            "-".into(),
        ]);
        Ok(Argv {
            command: "mcode".into(),
            args: a,
        })
    }

    /// (C3) Build argv for a ZCode CLI (`zcode`) headless reviewer turn:
    /// `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json [--resume <thread>] -p <pointer>`.
    /// The full assembled prompt rides in `prompt_file`, while `-p` carries a short pointer (like kimi).
    /// Model and `reasoningLevel` travel via `ZCODE_PERSONAL_PROVIDER_CONFIG_FILE` written by the runtime adapter,
    /// which also appends `--cwd <dir>` before `-p`. No fork.
    fn plan_zcode(&self, r: &Request) -> Result<Argv, EngineError> {
        if let Mode::Fork { .. } = r.mode {
            return Err(EngineError::UnsupportedMode {
                engine: EngineKind::Zcode,
                mode: "fork",
            });
        }
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        let prompt_file = r
            .prompt_file
            .as_ref()
            .ok_or(EngineError::MissingField("prompt_file"))?;
        let resume = matches!(r.mode, Mode::Resume { .. });
        let pointer = kimi_pointer_prompt(&prompt_file.to_string_lossy(), resume);
        let mut a: Vec<String> = vec![
            "--mode".into(),
            "plan".into(),
            "--disallowed-tools".into(),
            "Write,Edit,Bash,TodoWrite,Skill".into(),
            "--no-color".into(),
            "--no-browser".into(),
            "--output-format".into(),
            "stream-json".into(),
        ];
        if let Mode::Resume { thread, .. } = &r.mode {
            a.push("--resume".into());
            a.push(thread.clone());
        }
        a.push("-p".into());
        a.push(pointer);
        Ok(Argv {
            command: "zcode".into(),
            args: a,
        })
    }

    /// (C3) The provider id the mimo engine's inline config defines (`-m <id>/<model>`): one
    /// provider, the endpoint the roster names, so a model id can never reach another provider.
    pub const MIMO_PROVIDER_ID: &'static str = "c3-mimo";

    /// (C3) Build argv for a Xiaomi MiMo Code CLI headless reviewer turn:
    /// `mimo --print-logs --log-level WARN run --format json --title c3-<consultation id>
    /// -m c3-mimo/<model> [--variant <effort>] [-s <session>]`, the prompt on stdin. The global
    /// flags come before `run` (measured on mimo 0.1.18): `--print-logs --log-level WARN` puts the
    /// provider errors on stderr, which a resumed turn's empty stdout would otherwise lose. The
    /// title names the consultation (`Consultation id: <id>`, the prompt's last line) so a turn
    /// whose stdout came back empty can be found in `mimo session list`. The runtime adapter gives
    /// the child its environment (the inline config with the provider, the variants and the
    /// instructions; the deny-by-default permission; the isolation set). No fork.
    fn plan_mimo(&self, r: &Request) -> Result<Argv, EngineError> {
        if let Mode::Fork { .. } = r.mode {
            return Err(EngineError::UnsupportedMode {
                engine: EngineKind::Mimo,
                mode: "fork",
            });
        }
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        let mut a: Vec<String> = vec![
            "--print-logs".into(),
            "--log-level".into(),
            "WARN".into(),
            "run".into(),
            "--format".into(),
            "json".into(),
            "--title".into(),
            mimo_title(&r.prompt),
            "-m".into(),
            format!("{}/{}", Self::MIMO_PROVIDER_ID, r.model),
        ];
        if let Some(e) = &r.effort {
            if !e.trim().is_empty() {
                a.push("--variant".into());
                a.push(e.clone());
            }
        }
        if let Mode::Resume { thread, .. } = &r.mode {
            a.push("-s".into());
            a.push(thread.clone());
        }
        Ok(Argv {
            command: "mimo".into(),
            args: a,
        })
    }

    /// (C3) The tools a qwen reviewer turn may have: the read-only file tools. `list_directory` is
    /// off by default in qwen ("disabled by default because glob covers directory listing")
    /// and switched on by C3's settings layer (`tools.listDirectory.enabled`).
    pub const QWEN_CORE_TOOLS: [&'static str; 4] =
        ["read_file", "grep_search", "glob", "list_directory"];

    /// (C3) The tools every qwen turn excludes by name (`--exclude-tools`), a reviewer's and a
    /// worker's: delegating, networked, memory, goal, artifact, code-mode, media and scheduling tools.
    /// With [`Self::QWEN_WRITE_TOOLS`] these are ALL tool names of qwen 0.31.0 but the four of
    /// [`Self::QWEN_CORE_TOOLS`] (its `ToolNames` table plus `create_project` and `read_session`,
    /// which it registers only for a prompt that names an earlier session; the names of 0.29.5 are a
    /// part of them). Measured on 0.31.0: a name that is not registered in a run is taken without a
    /// word; a call of an excluded tool is answered "permission was declined. Matching deny rule".
    pub const QWEN_EXCLUDED_TOOLS: [&'static str; 70] = [
        "agent",
        "skill",
        "web_fetch",
        "web_search",
        "manage_memory",
        "search_memory",
        "enter_worktree",
        "exit_worktree",
        "record_artifact",
        "report_findings",
        "cron_create",
        "cron_list",
        "cron_delete",
        "loop_wakeup",
        "send_message",
        "tool_call",
        "tool_search",
        "read_mcp_resource",
        "read_session",
        "list_agents",
        "task_stop",
        "update_goal",
        "get_goal",
        "zoom_image",
        "advisor",
        "artifact",
        "ask_user_question",
        "ask_user_question_async",
        "autofix_pr",
        "create_project",
        "create_sub_session",
        "display_image",
        "enter_plan_mode",
        "exec",
        "exit_plan_mode",
        "image_gen",
        "list_sub_sessions",
        "lsp",
        "mcp_events",
        "omni_caption_audio",
        "omni_caption_image",
        "omni_clip_audio",
        "omni_clip_image",
        "omni_clip_video",
        "omni_convert_image",
        "omni_downsample_audio",
        "omni_downsample_image",
        "omni_downscale_video",
        "omni_extract_audio",
        "omni_extract_keyframes",
        "omni_ocr_image",
        "omni_recall_media_memory",
        "omni_transcribe_audio",
        "omni_understand_video_segments",
        "propose_goal",
        "prune_tool_result",
        "record_source",
        "request_shutdown",
        "save_memory",
        "structured_output",
        "subscribe_mcp_event",
        "task_create",
        "task_list",
        "task_update",
        "team_create",
        "team_delete",
        "team_plan_approval",
        "wait_for_user_input",
        "wait_sub_sessions",
        "workflow",
    ];

    /// (C3) The writing and executing tools a REVIEWER excludes on top. The CLI maps some names to one
    /// rule (measured on 0.31.0: excluding `notebook_edit` denies every edit and `monitor` denies the
    /// shell), so a worker, which keeps `edit`, `write_file` and `run_shell_command`, excludes none of
    /// them.
    pub const QWEN_WRITE_TOOLS: [&'static str; 6] = [
        "notebook_edit",
        "monitor",
        "todo_write",
        "run_shell_command",
        "edit",
        "write_file",
    ];

    /// (C3) The `--allowed-mcp-server-names` value of a qwen turn: a name no server has (with
    /// `--safe-mode` no MCP server starts at all; the init guard also requires none).
    pub const QWEN_NO_MCP_SERVER: &'static str = "none";

    /// (C3) Build argv for an Alibaba Qwen Code CLI headless reviewer turn:
    /// `qwen -o stream-json --safe-mode --approval-mode plan --core-tools <read tools>
    /// --exclude-tools <...> --allowed-mcp-server-names none -m <model> [--resume <session>]`, the
    /// prompt on stdin. A NEW turn's `--session-id <uuid>` is added by the runtime adapter (the id is
    /// made per turn). `--core-tools` is ignored under `--safe-mode` (the CLI says so on stderr) and
    /// kept as the second line. The CLI has no effort flag: the level travels in C3's settings layer
    /// (`model.reasoningEffort`, the runtime adapter). No fork.
    fn plan_qwen(&self, r: &Request) -> Result<Argv, EngineError> {
        if let Mode::Fork { .. } = r.mode {
            return Err(EngineError::UnsupportedMode {
                engine: EngineKind::Qwen,
                mode: "fork",
            });
        }
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        let mut a: Vec<String> = vec![
            "-o".into(),
            "stream-json".into(),
            "--safe-mode".into(),
            "--approval-mode".into(),
            "plan".into(),
            "--core-tools".into(),
            Self::QWEN_CORE_TOOLS.join(","),
            "--exclude-tools".into(),
            [&Self::QWEN_EXCLUDED_TOOLS[..], &Self::QWEN_WRITE_TOOLS[..]]
                .concat()
                .join(","),
            "--allowed-mcp-server-names".into(),
            Self::QWEN_NO_MCP_SERVER.into(),
            "-m".into(),
            r.model.clone(),
        ];
        if let Mode::Resume { thread, .. } = &r.mode {
            a.push("--resume".into());
            a.push(thread.clone());
        }
        Ok(Argv {
            command: "qwen".into(),
            args: a,
        })
    }

    fn plan_http(&self, r: &Request) -> Result<HttpPlan, EngineError> {
        if r.model.is_empty() {
            return Err(EngineError::MissingField("model"));
        }
        Ok(HttpPlan {
            provider: r.provider.clone(),
            model: r.model.clone(),
            prompt: r.prompt.clone(),
            schema_path: r.schema_path.clone(),
            effort: r.effort.clone(),
        })
    }
}

impl Engine for SubprocessEngine {
    fn capabilities(&self) -> Capabilities {
        capabilities(self.kind)
    }

    fn plan(&self, request: &Request) -> Result<LaunchPlan, EngineError> {
        self.check_lineage(request)?;
        match self.kind {
            EngineKind::Codex => Ok(LaunchPlan::Subprocess(self.plan_codex(request)?)),
            EngineKind::Agy => Ok(LaunchPlan::Subprocess(self.plan_agy(request)?)),
            EngineKind::Muse => Ok(LaunchPlan::Subprocess(self.plan_muse(request)?)),
            EngineKind::Claude => Ok(LaunchPlan::Subprocess(self.plan_claude(request)?)),
            EngineKind::Grok => Ok(LaunchPlan::Subprocess(self.plan_grok(request)?)),
            EngineKind::Kimi => Ok(LaunchPlan::Subprocess(self.plan_kimi(request)?)),
            EngineKind::Vibe => Ok(LaunchPlan::Subprocess(self.plan_vibe(request)?)),
            EngineKind::Mcode => Ok(LaunchPlan::Subprocess(self.plan_mcode(request)?)),
            EngineKind::Zcode => Ok(LaunchPlan::Subprocess(self.plan_zcode(request)?)),
            EngineKind::Mimo => Ok(LaunchPlan::Subprocess(self.plan_mimo(request)?)),
            EngineKind::Qwen => Ok(LaunchPlan::Subprocess(self.plan_qwen(request)?)),
            EngineKind::Http => Ok(LaunchPlan::Http(self.plan_http(request)?)),
        }
    }

    fn precheck(&self, turn: &TurnRequest) -> Result<(), EngineError> {
        if self.kind == EngineKind::Muse {
            // The pure half of Get-MuseLaunchBlock: a set API-key variable would bill the
            // Muse Code subscription per token. The oauth/auth.json half is completed by the
            // runtime (it reads ~/.config/muse/auth.json), which may extend this guard.
            for name in MUSE_API_KEY_VARS {
                if let Ok(v) = std::env::var(name) {
                    if !v.trim().is_empty() {
                        return Err(EngineError::Precheck(format!(
                            "{name} is set: a muse run would bill per token instead of the Muse Code subscription; unset it (the muse process would inherit it)"
                        )));
                    }
                }
            }
        }
        let _ = turn;
        Ok(())
    }

    fn run(&self, _turn: &TurnRequest) -> Result<AttemptOutcome, EngineError> {
        // SubprocessEngine is the pure plan/capabilities half of the contract. Running a
        // turn (subprocess launch, event stream, reply ingestion, format repair) lives in
        // the c3 crate's per-engine adapters, which delegate here only for `plan`.
        Err(EngineError::PlanOnly)
    }

    fn continue_turn(&self, _turn: &TurnRequest) -> Result<AttemptOutcome, EngineError> {
        Err(EngineError::PlanOnly)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_request() -> Request {
        Request {
            prompt: "x".into(),
            brief_path: None,
            model: "gpt-6-astra".into(),
            provider: "openai".into(),
            engine: EngineKind::Codex,
            effort: Some("high".into()),
            timeout_sec: 1800.0,
            mode: Mode::New,
            sandbox: "read-only".into(),
            schema_path: Some(PathBuf::from("schema.json")),
            extra_config: vec![],
            agent_config: vec![],
            output_last_message: Some(PathBuf::from("last.md")),
            prompt_file: None,
            max_model_steps: None,
            new_thread: None,
            add_dirs: Vec::new(),
        }
    }

    fn subprocess_argv(kind: EngineKind, r: &Request) -> Argv {
        match SubprocessEngine::new(kind).plan(r).unwrap() {
            LaunchPlan::Subprocess(a) => a,
            LaunchPlan::Http(_) => panic!("expected a subprocess argv"),
        }
    }

    #[test]
    fn codex_argv_shape() {
        let argv = subprocess_argv(EngineKind::Codex, &base_request());
        assert_eq!(
            argv.to_command_string(),
            "codex exec --sandbox read-only --color never --json -m gpt-6-astra \
             -c model_reasoning_effort=\"high\" -c model_provider=\"openai\" \
             -o last.md --output-schema schema.json -"
        );
    }

    #[test]
    fn codex_fork_pushes_thread_id() {
        let mut r = base_request();
        r.mode = Mode::Fork {
            thread: "T-99".into(),
            lineage: r.lineage(),
        };
        let argv = subprocess_argv(EngineKind::Codex, &r);
        // fork must be followed by the parent thread id, then `-` (F03-1).
        assert_eq!(
            argv.to_command_string(),
            "codex exec --sandbox read-only --color never --json -m gpt-6-astra \
             -c model_reasoning_effort=\"high\" -c model_provider=\"openai\" \
             -o last.md --output-schema schema.json fork T-99 -"
        );
    }

    #[test]
    fn codex_resume_options_precede_subcommand() {
        let mut r = base_request();
        r.mode = Mode::Resume {
            thread: "abc".into(),
            lineage: r.lineage(),
        };
        let argv = subprocess_argv(EngineKind::Codex, &r);
        let pos_schema = argv
            .args
            .iter()
            .position(|a| a == "--output-schema")
            .unwrap();
        let pos_resume = argv.args.iter().position(|a| a == "resume").unwrap();
        assert!(pos_schema < pos_resume, "exec options precede resume");
        assert_eq!(argv.args.last().unwrap(), "-");
    }

    #[test]
    fn toml_escaping_on_c_values() {
        let mut r = base_request();
        r.provider = "we\"ird\\p".into();
        let argv = subprocess_argv(EngineKind::Codex, &r);
        assert!(argv
            .args
            .iter()
            .any(|a| a == "model_provider=\"we\\\"ird\\\\p\""));
    }

    #[test]
    fn agy_and_muse_reject_fork() {
        let mut r = base_request();
        r.engine = EngineKind::Agy;
        r.mode = Mode::Fork {
            thread: "t".into(),
            lineage: r.lineage(),
        };
        assert_eq!(
            SubprocessEngine::new(EngineKind::Agy).plan(&r),
            Err(EngineError::UnsupportedMode {
                engine: EngineKind::Agy,
                mode: "fork"
            })
        );
        let mut r2 = base_request();
        r2.engine = EngineKind::Muse;
        r2.prompt_file = Some(PathBuf::from("p.txt"));
        r2.mode = Mode::Fork {
            thread: "t".into(),
            lineage: r2.lineage(),
        };
        assert_eq!(
            SubprocessEngine::new(EngineKind::Muse).plan(&r2),
            Err(EngineError::UnsupportedMode {
                engine: EngineKind::Muse,
                mode: "fork"
            })
        );
    }

    #[test]
    fn cross_lineage_resume_is_refused() {
        let mut r = base_request();
        r.mode = Mode::Resume {
            thread: "abc".into(),
            lineage: Lineage("someone :: else".into()),
        };
        assert!(matches!(
            SubprocessEngine::new(EngineKind::Codex).plan(&r),
            Err(EngineError::LineageMismatch { .. })
        ));
    }

    #[test]
    fn agy_and_muse_shapes() {
        let mut a = base_request();
        a.engine = EngineKind::Agy;
        let agy = subprocess_argv(EngineKind::Agy, &a);
        assert_eq!(agy.command, "agy");
        assert_eq!(agy.args[0], "-p=");
        assert!(agy.args.contains(&"--json-schema".to_string()));
        assert!(agy.args.contains(&"--effort".to_string()));

        let mut r = base_request();
        r.engine = EngineKind::Muse;
        r.prompt_file = Some(PathBuf::from("p.txt"));
        r.max_model_steps = Some(3);
        let muse = subprocess_argv(EngineKind::Muse, &r);
        assert_eq!(muse.args[0], "exec");
        assert!(muse.args.contains(&"--disable-shell".to_string()));
        assert!(muse.args.contains(&"--max-model-steps".to_string()));
    }

    #[test]
    fn claude_argv_new_resume_fork() {
        let mut r = base_request();
        r.engine = EngineKind::Claude;
        r.model = "sonnet".into();
        r.schema_path = None;
        r.output_last_message = None;
        r.new_thread = Some("11111111-2222-3333-4444-555555555555".into());
        r.max_model_steps = Some(7);
        let a = subprocess_argv(EngineKind::Claude, &r);
        assert_eq!(a.command, "claude");
        assert_eq!(
            a.to_command_string(),
            "claude -p --output-format stream-json --verbose --restricted --strict-mcp-config --disable-slash-commands --tools Read,Grep,Glob --permission-mode dontAsk --model sonnet --effort high --max-turns 7 --session-id 11111111-2222-3333-4444-555555555555"
        );
        r.mode = Mode::Fork {
            thread: "p".into(),
            lineage: r.lineage(),
        };
        let f = subprocess_argv(EngineKind::Claude, &r);
        assert!(f.to_command_string().ends_with("--resume p --fork-session"));
        assert_eq!(capabilities(EngineKind::Claude).file_prefix, "claudecode");
    }

    #[test]
    fn http_plans_a_request_not_an_argv() {
        let mut r = base_request();
        r.engine = EngineKind::Http;
        match SubprocessEngine::new(EngineKind::Http).plan(&r).unwrap() {
            LaunchPlan::Http(h) => {
                assert_eq!(h.model, "gpt-6-astra");
                assert_eq!(h.provider, "openai");
            }
            LaunchPlan::Subprocess(_) => panic!("http must plan a request"),
        }
    }

    #[test]
    fn prompt_delivery_per_engine() {
        assert_eq!(
            capabilities(EngineKind::Codex).prompt_delivery,
            PromptDelivery::Stdin
        );
        assert_eq!(
            capabilities(EngineKind::Agy).prompt_delivery,
            PromptDelivery::StdinNdjsonLine
        );
        assert_eq!(
            capabilities(EngineKind::Muse).prompt_delivery,
            PromptDelivery::PromptFile
        );
        assert_eq!(
            capabilities(EngineKind::Mimo).prompt_delivery,
            PromptDelivery::Stdin
        );
    }

    fn valid_raw() -> RawReply {
        RawReply {
            schema_version: "1".into(),
            verdict: "ACCEPT".into(),
            verdict_reason: "ok".into(),
            reply_markdown: "body".into(),
            findings: vec![RawFinding {
                severity: "blocker".into(),
                locations: vec![RawLocation {
                    path: "a.rs".into(),
                    line: Some(Value::from(5)),
                    extra: Map::new(),
                }],
                claim: "c".into(),
                trigger: "t".into(),
                evidence: vec![RawEvidence {
                    kind: "read-code".into(),
                    reference: "a.rs:5".into(),
                    observation: "o".into(),
                    extra: Map::new(),
                }],
                verification: "v".into(),
                remedy: "r".into(),
                supersedes: vec![],
                extra: Map::new(),
            }],
            prior_findings: vec![RawPriorFinding {
                id: "F01-1".into(),
                status: "fixed".into(),
                note: "n".into(),
                extra: Map::new(),
            }],
            unproven: vec![],
            first_run_checklist: vec![],
            extra: Map::new(),
        }
    }

    #[test]
    fn valid_reply_converts() {
        let s = StructuredReply::try_from(valid_raw()).unwrap();
        assert_eq!(s.verdict, Verdict::Accept);
        assert_eq!(s.findings[0].severity, Severity::Blocker);
        assert_eq!(s.findings[0].locations[0].line, Some(5));
        assert_eq!(s.findings[0].evidence[0].kind, EvidenceKind::ReadCode);
        assert_eq!(s.prior_findings[0].status, PriorStatus::Fixed);
    }

    #[test]
    fn bad_schema_version_is_checked_first() {
        let mut r = valid_raw();
        r.schema_version = "2".into();
        r.verdict = "NONSENSE".into();
        assert_eq!(
            StructuredReply::try_from(r),
            Err(ReplyValidationError::BadSchemaVersion("2".into()))
        );
    }

    #[test]
    fn bad_verdict_severity_kind_and_status_are_rejected() {
        let mut r = valid_raw();
        r.verdict = "MAYBE".into();
        assert_eq!(
            StructuredReply::try_from(r),
            Err(ReplyValidationError::BadVerdict("MAYBE".into()))
        );

        let mut r = valid_raw();
        r.findings[0].severity = "critical".into();
        assert_eq!(
            StructuredReply::try_from(r),
            Err(ReplyValidationError::BadSeverity {
                finding: 0,
                value: "critical".into()
            })
        );

        let mut r = valid_raw();
        r.findings[0].evidence[0].kind = "guessed".into();
        assert_eq!(
            StructuredReply::try_from(r),
            Err(ReplyValidationError::BadEvidenceKind {
                finding: 0,
                evidence: 0,
                value: "guessed".into()
            })
        );

        let mut r = valid_raw();
        r.prior_findings[0].status = "maybe".into();
        assert_eq!(
            StructuredReply::try_from(r),
            Err(ReplyValidationError::BadPriorStatus {
                index: 0,
                value: "maybe".into()
            })
        );
    }

    #[test]
    fn missing_location_line_is_rejected() {
        // A location object that came without a `line` key parses to `None` and is rejected.
        let raw: RawReply = serde_json::from_str(
            r#"{"schema_version":"1","verdict":"HOLD","verdict_reason":"","reply_markdown":"",
                "findings":[{"severity":"note","locations":[{"path":"a.rs"}],"claim":"","trigger":"",
                "evidence":[],"verification":"","remedy":"","supersedes":[]}],
                "prior_findings":[],"unproven":[],"first_run_checklist":[]}"#,
        )
        .unwrap();
        assert_eq!(
            StructuredReply::try_from(raw),
            Err(ReplyValidationError::LocationMissingLine {
                finding: 0,
                location: 0
            })
        );
        // ... but a present `null` line is fine.
        let raw2: RawReply = serde_json::from_str(
            r#"{"schema_version":"1","verdict":"HOLD","verdict_reason":"","reply_markdown":"",
                "findings":[{"severity":"note","locations":[{"path":"a.rs","line":null}],"claim":"","trigger":"",
                "evidence":[],"verification":"","remedy":"","supersedes":[]}],
                "prior_findings":[],"unproven":[],"first_run_checklist":[]}"#,
        )
        .unwrap();
        let s = StructuredReply::try_from(raw2).unwrap();
        assert_eq!(s.findings[0].locations[0].line, None);
    }

    fn raw_with_line(line: serde_json::Value) -> RawReply {
        let mut r = valid_raw();
        r.findings[0].locations = vec![RawLocation {
            path: "a.rs".into(),
            line: Some(line),
            extra: Map::new(),
        }];
        r
    }

    #[test]
    fn line_1e30_is_out_of_range_rendered_dotnet_style() {
        // A whole-numbered float (`1e30`) is accepted as an integer, then bounds-checked; the
        // value renders as .NET's `1E+30` (matching the plugin's `ConvertFrom-Json` double).
        let err = StructuredReply::try_from(raw_with_line(serde_json::json!(1e30))).unwrap_err();
        assert_eq!(
            err,
            ReplyValidationError::LocationLineOutOfRange {
                finding: 0,
                location: 0,
                value: "1E+30".into()
            }
        );
        assert_eq!(
            err.to_string(),
            "findings[0].locations[0].line '1E+30' is outside 1..2147483647"
        );
    }

    #[test]
    fn line_non_integer_float_is_rejected() {
        let err = StructuredReply::try_from(raw_with_line(serde_json::json!(5.5))).unwrap_err();
        assert_eq!(
            err,
            ReplyValidationError::LocationLineNotInteger {
                finding: 0,
                location: 0,
                value: "5.5".into()
            }
        );
    }

    #[test]
    fn line_integer_valued_float_and_zero_bounds() {
        // `5.0` is a whole number in range -> accepted as 5.
        let s = StructuredReply::try_from(raw_with_line(serde_json::json!(5.0))).unwrap();
        assert_eq!(s.findings[0].locations[0].line, Some(5));
        // 0 is below the 1..2147483647 range.
        let err = StructuredReply::try_from(raw_with_line(serde_json::json!(0))).unwrap_err();
        assert_eq!(
            err,
            ReplyValidationError::LocationLineOutOfRange {
                finding: 0,
                location: 0,
                value: "0".into()
            }
        );
    }

    // (C3) the kimi brief-pointer prompt and the argv-length guard.
    #[test]
    fn kimi_pointer_prompt_names_the_file_and_notes_a_resume() {
        let p = kimi_pointer_prompt("C:\\tmp\\brief.txt", false);
        assert!(
            p.starts_with("Your brief is the file C:\\tmp\\brief.txt."),
            "{p}"
        );
        assert!(p.contains("Read it completely first"), "{p}");
        assert!(!p.contains("continues our existing session"), "{p}");
        let r = kimi_pointer_prompt("C:\\tmp\\brief.txt", true);
        assert!(r.contains("continues our existing session"), "{r}");
    }

    #[test]
    fn kimi_argv_carries_the_pointer_not_the_inline_prompt() {
        let mut r = base_request();
        r.engine = EngineKind::Kimi;
        r.model = "kimi-code/k3".into();
        r.prompt = "THE FULL PROMPT BODY SHOULD NOT APPEAR IN ARGV".into();
        r.prompt_file = Some(PathBuf::from("C:\\tmp\\codex-consult-prompt-abc.txt"));
        let argv = subprocess_argv(EngineKind::Kimi, &r);
        let cmd = argv.to_command_string();
        assert!(cmd.contains("-p "), "{cmd}");
        assert!(
            cmd.contains("Your brief is the file C:\\tmp\\codex-consult-prompt-abc.txt."),
            "the argv names the prompt file: {cmd}"
        );
        assert!(
            !cmd.contains("THE FULL PROMPT BODY"),
            "the full prompt must NOT ride in argv: {cmd}"
        );
        assert!(cmd.contains("--output-format stream-json"), "{cmd}");
        assert!(cmd.contains("-m kimi-code/k3"), "{cmd}");
    }

    #[test]
    fn kimi_plan_needs_a_prompt_file() {
        let mut r = base_request();
        r.engine = EngineKind::Kimi;
        r.model = "kimi-code/k3".into();
        r.prompt_file = None;
        let err = SubprocessEngine::new(EngineKind::Kimi)
            .plan(&r)
            .unwrap_err();
        assert_eq!(err, EngineError::MissingField("prompt_file"));
    }

    #[test]
    fn kimi_resume_adds_the_session_flag() {
        let mut r = base_request();
        r.engine = EngineKind::Kimi;
        r.model = "kimi-code/k3".into();
        r.prompt_file = Some(PathBuf::from("/tmp/p.txt"));
        r.mode = Mode::Resume {
            thread: "session_11111111-2222-3333-4444-555555555555".into(),
            lineage: r.lineage(),
        };
        let cmd = subprocess_argv(EngineKind::Kimi, &r).to_command_string();
        assert!(
            cmd.contains("-S session_11111111-2222-3333-4444-555555555555"),
            "{cmd}"
        );
        assert!(cmd.contains("continues our existing session"), "{cmd}");
    }

    #[test]
    fn kimi_argv_prompt_length_guard_constant() {
        // The guard refuses a composed pointer longer than this; the pointer is short in practice.
        assert_eq!(KIMI_MAX_ARGV_PROMPT, 30_000);
        let short = kimi_pointer_prompt("/tmp/p.txt", false);
        assert!(short.len() < KIMI_MAX_ARGV_PROMPT);
        // A pathological absolute path would push the pointer over the limit.
        let long_path = "/tmp/".to_string() + &"a".repeat(KIMI_MAX_ARGV_PROMPT);
        assert!(kimi_pointer_prompt(&long_path, false).len() > KIMI_MAX_ARGV_PROMPT);
    }

    #[test]
    fn vibe_argv_new_and_resume() {
        let mut r = base_request();
        r.engine = EngineKind::Vibe;
        r.model = "mistral-large-4".into();
        r.effort = Some("high".into());
        r.prompt_file = Some(PathBuf::from("/tmp/vibe-prompt.txt"));
        let cmd = subprocess_argv(EngineKind::Vibe, &r).to_command_string();
        assert!(cmd.contains("--prompt-file /tmp/vibe-prompt.txt"), "{cmd}");
        assert!(cmd.contains("--output streaming"), "{cmd}");
        assert!(cmd.contains("--model mistral-large-4"), "{cmd}");
        assert!(cmd.contains("--thinking high"), "{cmd}");
        assert!(cmd.contains("--approval-policy ask"), "{cmd}");
        assert!(cmd.contains("--enabled-tools read_file"), "{cmd}");

        r.mode = Mode::Resume {
            thread: "a3f84518-286a-6622-fa12-fbb16cafc223".into(),
            lineage: r.lineage(),
        };
        let resume_cmd = subprocess_argv(EngineKind::Vibe, &r).to_command_string();
        assert!(
            resume_cmd.contains("--resume a3f84518-286a-6622-fa12-fbb16cafc223"),
            "{resume_cmd}"
        );
        assert!(!resume_cmd.contains("--model "), "{resume_cmd}");
        assert!(!resume_cmd.contains("--thinking "), "{resume_cmd}");
        assert!(
            resume_cmd.contains("--approval-policy ask --enabled-tools read_file"),
            "{resume_cmd}"
        );

        r.mode = Mode::Fork {
            thread: "a3f84518-286a-6622-fa12-fbb16cafc223".into(),
            lineage: r.lineage(),
        };
        let err = SubprocessEngine::new(EngineKind::Vibe)
            .plan(&r)
            .unwrap_err();
        assert_eq!(
            err,
            EngineError::UnsupportedMode {
                engine: EngineKind::Vibe,
                mode: "fork",
            }
        );
    }

    /// (0.2.16, W2a-1/W2a-2) A vibe reviewer turn is read-only by an ALLOW list: exactly one
    /// `--enabled-tools` per tool of `VIBE_ENABLED_TOOLS` (only `read_file`), the `ask` approval
    /// policy, and none of the 0.2.15 flags - no `--auto-approve` (it bypassed the per-call
    /// resolver: shell and MCP calls ran unasked), no `--trust` (it loaded the reviewed revision's
    /// `.vibe/` hooks and MCP servers), no `--disabled-tools` deny list.
    #[test]
    fn vibe_argv_is_an_allow_list_without_trust_or_auto_approve() {
        assert_eq!(SubprocessEngine::VIBE_ENABLED_TOOLS, ["read_file"]);
        let mut r = base_request();
        r.engine = EngineKind::Vibe;
        r.model = "mistral-large-4".into();
        r.prompt_file = Some(PathBuf::from("/tmp/vibe-prompt.txt"));
        for mode in [
            Mode::New,
            Mode::Resume {
                thread: "a3f84518-286a-6622-fa12-fbb16cafc223".into(),
                lineage: r.lineage(),
            },
        ] {
            r.mode = mode;
            let argv = subprocess_argv(EngineKind::Vibe, &r);
            let a = &argv.args;
            for banned in [
                "--auto-approve",
                "--yolo",
                "--trust",
                "--disabled-tools",
                "--smart-approve",
                "--agent",
                "--add-dir",
                "--worktree",
            ] {
                assert!(!a.iter().any(|x| x == banned), "{banned} in {a:?}");
            }
            let enabled: Vec<&str> = a
                .windows(2)
                .filter(|w| w[0] == "--enabled-tools")
                .map(|w| w[1].as_str())
                .collect();
            assert_eq!(enabled, vec!["read_file"], "{a:?}");
            let policy: Vec<&str> = a
                .windows(2)
                .filter(|w| w[0] == "--approval-policy")
                .map(|w| w[1].as_str())
                .collect();
            assert_eq!(policy, vec!["ask"], "{a:?}");
        }
    }

    #[test]
    fn mcode_argv_new_and_resume() {
        let mut r = base_request();
        r.engine = EngineKind::Mcode;
        r.model = "MiniMax-M4".into();
        r.effort = Some("medium".into());
        let cmd = subprocess_argv(EngineKind::Mcode, &r).to_command_string();
        assert!(
            cmd.starts_with("mcode exec --model minimax/MiniMax-M4"),
            "{cmd}"
        );
        assert!(cmd.contains("--effort medium"), "{cmd}");
        assert!(cmd.contains("--permission smart"), "{cmd}");
        assert!(cmd.contains("--no-ptc"), "{cmd}");
        assert!(cmd.contains("--output-format stream-json"), "{cmd}");
        assert!(cmd.contains("--input -"), "{cmd}");

        // Already-qualified provider/model is preserved verbatim.
        r.model = "minimax/MiniMax-M3.1-Flash".into();
        r.mode = Mode::Resume {
            thread: "mvs_abc123".into(),
            lineage: r.lineage(),
        };
        let resume_cmd = subprocess_argv(EngineKind::Mcode, &r).to_command_string();
        assert!(
            resume_cmd.contains("--model minimax/MiniMax-M3.1-Flash"),
            "{resume_cmd}"
        );
        assert!(resume_cmd.contains("--session mvs_abc123"), "{resume_cmd}");

        r.mode = Mode::Fork {
            thread: "mvs_abc123".into(),
            lineage: r.lineage(),
        };
        let err = SubprocessEngine::new(EngineKind::Mcode)
            .plan(&r)
            .unwrap_err();
        assert_eq!(
            err,
            EngineError::UnsupportedMode {
                engine: EngineKind::Mcode,
                mode: "fork",
            }
        );
    }

    #[test]
    fn zcode_argv_new_and_resume() {
        let mut r = base_request();
        r.engine = EngineKind::Zcode;
        r.model = "GLM-5.4".into();
        r.effort = Some("high".into());
        r.prompt_file = Some(PathBuf::from("C:\\tmp\\zcode-prompt.txt"));
        let cmd = subprocess_argv(EngineKind::Zcode, &r).to_command_string();
        assert!(cmd.contains("--mode plan"), "{cmd}");
        assert!(
            cmd.contains("--disallowed-tools Write,Edit,Bash,TodoWrite,Skill"),
            "{cmd}"
        );
        assert!(cmd.contains("--no-color --no-browser"), "{cmd}");
        assert!(cmd.contains("--output-format stream-json"), "{cmd}");
        assert!(cmd.contains("zcode-prompt.txt"), "{cmd}");

        r.mode = Mode::Resume {
            thread: "sess_xyz789".into(),
            lineage: r.lineage(),
        };
        let resume_cmd = subprocess_argv(EngineKind::Zcode, &r).to_command_string();
        assert!(resume_cmd.contains("--resume sess_xyz789"), "{resume_cmd}");
        assert!(
            resume_cmd.contains("continues our existing session"),
            "{resume_cmd}"
        );

        r.mode = Mode::Fork {
            thread: "sess_xyz789".into(),
            lineage: r.lineage(),
        };
        let err = SubprocessEngine::new(EngineKind::Zcode)
            .plan(&r)
            .unwrap_err();
        assert_eq!(
            err,
            EngineError::UnsupportedMode {
                engine: EngineKind::Zcode,
                mode: "fork",
            }
        );
    }

    #[test]
    fn mimo_argv_new_and_resume() {
        let mut r = base_request();
        r.engine = EngineKind::Mimo;
        r.model = "mimo-v2.6-pro".into();
        r.effort = Some("high".into());
        r.prompt =
            "Read the brief.\r\nConsultation id: 0b1c2d3e-aaaa-4bbb-8ccc-1234567890ab".into();
        let a = subprocess_argv(EngineKind::Mimo, &r);
        assert_eq!(a.command, "mimo");
        assert_eq!(
            a.to_command_string(),
            "mimo --print-logs --log-level WARN run --format json --title c3-0b1c2d3e-aaaa-4bbb-8ccc-1234567890ab -m c3-mimo/mimo-v2.6-pro --variant high"
        );
        // the prompt never rides in argv
        assert!(!a.args.iter().any(|x| x.contains("Read the brief")));

        r.effort = None;
        r.prompt = "no id here".into();
        r.mode = Mode::Resume {
            thread: "ses_0123456789abcdefABCDEFghij".into(),
            lineage: r.lineage(),
        };
        let resume = subprocess_argv(EngineKind::Mimo, &r).to_command_string();
        assert!(resume.contains("--title c3-review "), "{resume}");
        assert!(!resume.contains("--variant"), "{resume}");
        assert!(
            resume.ends_with("-m c3-mimo/mimo-v2.6-pro -s ses_0123456789abcdefABCDEFghij"),
            "{resume}"
        );

        r.mode = Mode::Fork {
            thread: "ses_x".into(),
            lineage: r.lineage(),
        };
        assert_eq!(
            SubprocessEngine::new(EngineKind::Mimo)
                .plan(&r)
                .unwrap_err(),
            EngineError::UnsupportedMode {
                engine: EngineKind::Mimo,
                mode: "fork",
            }
        );
        r.mode = Mode::New;
        r.model = String::new();
        assert_eq!(
            SubprocessEngine::new(EngineKind::Mimo)
                .plan(&r)
                .unwrap_err(),
            EngineError::MissingField("model")
        );
        assert_eq!(capabilities(EngineKind::Mimo).file_prefix, "mimo");
        assert!(!capabilities(EngineKind::Mimo).fork);
    }

    #[test]
    fn mimo_title_keeps_the_consultation_id_only() {
        assert_eq!(mimo_title("x\nConsultation id: abc-1."), "c3-abc-1");
        assert_eq!(
            mimo_title("Consultation id: a\nConsultation id: b; rm -rf"),
            "c3-b"
        );
        assert_eq!(mimo_title("Consultation id: "), "c3-review");
        assert_eq!(mimo_title(""), "c3-review");
        let long = format!("Consultation id: {}", "z".repeat(100));
        assert_eq!(mimo_title(&long).len(), 3 + 64);
    }

    #[test]
    fn qwen_argv_new_and_resume() {
        let mut r = base_request();
        r.engine = EngineKind::Qwen;
        r.model = "qwen4-max".into();
        r.effort = Some("high".into());
        r.prompt = "Read the brief.\nConsultation id: abc".into();
        let a = subprocess_argv(EngineKind::Qwen, &r);
        assert_eq!(a.command, "qwen");
        let cmd = a.to_command_string();
        assert!(
            cmd.starts_with("qwen -o stream-json --safe-mode --approval-mode plan --core-tools read_file,grep_search,glob,list_directory --exclude-tools agent,skill,"),
            "{cmd}"
        );
        assert!(
            cmd.ends_with(
                ",notebook_edit,monitor,todo_write,run_shell_command,edit,write_file --allowed-mcp-server-names none -m qwen4-max"
            ),
            "{cmd}"
        );
        // no effort flag, the prompt never rides in argv, no session id in the plan
        assert!(!cmd.contains("high"), "{cmd}");
        assert!(!a.args.iter().any(|x| x.contains("Read the brief")));
        assert!(!cmd.contains("--session-id"), "{cmd}");

        r.mode = Mode::Resume {
            thread: "0b1c2d3e-aaaa-4bbb-8ccc-1234567890ab".into(),
            lineage: r.lineage(),
        };
        let resume = subprocess_argv(EngineKind::Qwen, &r).to_command_string();
        assert!(
            resume.ends_with("-m qwen4-max --resume 0b1c2d3e-aaaa-4bbb-8ccc-1234567890ab"),
            "{resume}"
        );

        r.mode = Mode::Fork {
            thread: "x".into(),
            lineage: r.lineage(),
        };
        assert_eq!(
            SubprocessEngine::new(EngineKind::Qwen)
                .plan(&r)
                .unwrap_err(),
            EngineError::UnsupportedMode {
                engine: EngineKind::Qwen,
                mode: "fork",
            }
        );
        r.mode = Mode::New;
        r.model = String::new();
        assert_eq!(
            SubprocessEngine::new(EngineKind::Qwen)
                .plan(&r)
                .unwrap_err(),
            EngineError::MissingField("model")
        );
        let caps = capabilities(EngineKind::Qwen);
        assert_eq!(caps.file_prefix, "qwen");
        // the two exclusion lists and the reading tools have no name in common, and none twice
        let mut names: Vec<&str> = SubprocessEngine::QWEN_CORE_TOOLS.to_vec();
        names.extend(SubprocessEngine::QWEN_EXCLUDED_TOOLS);
        names.extend(SubprocessEngine::QWEN_WRITE_TOOLS);
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all);
        assert!(!caps.fork);
        assert!(caps.resume);
        assert_eq!(caps.prompt_delivery, PromptDelivery::Stdin);
    }
}

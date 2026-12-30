//! `c3 consult` — one consultation (milestone 2). The argument surface mirrors
//! `codex-consult.ps1` (see `docs/port/cli-surface.md`); the flow lives in
//! [`crate::consult`] and the engine adapters in [`crate::engines`].

use clap::Args;

use crate::consult::args::Options;

/// Arguments of `c3 consult` (see `docs/port/cli-surface.md`). A PowerShell `-PascalCase`
/// parameter becomes a `--kebab-case` flag; `[string[]]` parameters are natively repeatable.
#[derive(Args, Debug, Default)]
pub struct ConsultArgs {
    /// The task slug (letters, digits, dot, dash, underscore). Required by every form but
    /// `--explain` (refused with the plugin's text when missing, exit 1).
    #[arg(long, default_value = "")]
    pub task: String,
    /// (wave 27, R13 D5) `coordinate | consult | providers`: print that skill of the plugin for a
    /// host without skills (`-Explain`); takes no other parameter.
    #[arg(long)]
    pub explain: Option<String>,
    /// Where consultations are stored; a relative path resolves against the repo root.
    #[arg(long, default_value = ".collab")]
    pub collab_dir: String,
    /// new | fork | resume (empty = auto: fork the newest thread of this lineage, else new).
    #[arg(long, default_value = "")]
    pub mode: String,
    /// The thread (uuid) to fork or resume; needs --mode fork or resume.
    #[arg(long, default_value = "")]
    pub thread: String,
    /// The brief file (repo-relative or absolute); c3 never writes briefs.
    #[arg(long, default_value = "")]
    pub brief: String,
    /// The ask, prepended to the prompt.
    #[arg(long, default_value = "")]
    pub prompt: String,
    /// The model id.
    #[arg(long, default_value = "")]
    pub model: String,
    /// framing | decision | checkpoint | core-contract | acceptance | diff-review | stuck | chore.
    #[arg(long, default_value = "")]
    pub purpose: String,
    /// low | medium | high | xhigh | max (mapped through the endpoint's effort vocabulary; empty =
    /// max, the highest level the reviewer takes, and low for a chore).
    #[arg(long, default_value = "")]
    pub effort: String,
    /// read-only | workspace-write (danger-full-access is refused).
    #[arg(long, default_value = "")]
    pub sandbox: String,
    /// The reply_markdown word cap (0 = the purpose preset).
    #[arg(long, default_value_t = 0)]
    pub max_words: i64,
    /// The run timeout in seconds (0 = the purpose default).
    #[arg(long, default_value_t = 0)]
    pub timeout_sec: i64,
    /// The timeout-continuation budget (-1 = min(timeout, 900); 0 = no continuation).
    #[arg(long, default_value_t = -1)]
    pub continue_sec: i64,
    /// The stall cut in seconds without an event (0 = off; -1 = the roster entry's stall_sec,
    /// else 1800 when the turn runs at max or xhigh, 900 otherwise). `allow_hyphen_values` so a negative value reaches the validator.
    #[arg(long, allow_hyphen_values = true, default_value_t = -1)]
    pub stall_sec: i64,
    /// (wave 8 = plugin wave 30) The quota budget of a codex run in percent of its 5-hour window:
    /// the main turn is stopped there, the partial kept (0 = off; unset = CODEX_CONSULT_QUOTA_BUDGET,
    /// else off: a run that has started goes on to the vendor's own limit).
    #[arg(long, allow_hyphen_values = true)]
    pub budget: Option<i64>,
    /// base..head or base...head (diff-review / acceptance only).
    #[arg(long, default_value = "")]
    pub range: String,
    /// Review this revision: every reviewer runs in a throwaway detached worktree of it (the brief
    /// and the task's handoffs copied in; an http reviewer's pack is built from it), removed after
    /// the run; a panel gives every member its own worktree of the same commit.
    #[arg(long, default_value = "")]
    pub rev: String,
    /// Hand the reviewer the change as a patch: `git diff <range>` (base..head, base...head, or one
    /// revision against the working tree: its tracked changes, new files with `--diff-untracked`) is
    /// written into the task's handoffs as
    /// `<stem>.<sha256>.patch` (.collab/, .c3/ and ignored or .c3ignore'd files left out,
    /// secret-shaped values redacted) and named in the prompt (an http reviewer gets it in its
    /// pack); the ledger records the range, the patch's sha256 and the redaction count.
    #[arg(long, default_value = "")]
    pub diff: String,
    /// With a one-revision `--diff`: the patch holds the tracked changes only - the default, which
    /// this flag only names (the untracked files left out are named before the reviewer starts).
    #[arg(long)]
    pub diff_tracked_only: bool,
    /// With a one-revision `--diff`: carry the untracked, not ignored files in the patch too, with
    /// their content (through the redactor).
    #[arg(long)]
    pub diff_untracked: bool,
    /// The handoff base name (a slug); default `reply`.
    #[arg(long, default_value = "")]
    pub reply_name: String,
    /// A file bound to the review (repeatable).
    #[arg(long)]
    pub artifact: Vec<String>,
    /// A plain-text (0.1) consultation: no schema, no findings bookkeeping.
    #[arg(long)]
    pub raw: bool,
    /// Explicit path to the codex launcher (env override: CODEX_CONSULT_EXE).
    #[arg(long, default_value = "")]
    pub codex_exe: String,
    /// The provider label; needs --model.
    #[arg(long, default_value = "")]
    pub provider: String,
    /// (--engine http) The environment variable the API key is read from (default:
    /// OPENROUTER_API_KEY). The key value itself is never a flag.
    #[arg(long, default_value = "")]
    pub key_env: String,
    /// (--engine http) The API base URL (https:// only; default: OpenRouter's).
    #[arg(long, default_value = "")]
    pub base_url: String,
    /// (--engine http) The reviewer pack periphery budget in tokens (0..=200000; 0 = none).
    /// `allow_hyphen_values` so the -1 "not given" sentinel and a negative refusal reach the
    /// validator instead of clap rejecting it.
    #[arg(long, allow_hyphen_values = true, default_value_t = -1)]
    pub pack_budget: i64,
    /// (--engine http) A federation peer to bring into the reviewer pack (repeatable). Refused
    /// for codex/agy/muse, which read the repository through their own tools.
    #[arg(long)]
    pub peer: Vec<String>,
    /// (--engine http) `--peers all`: bring every peer this project may use in packs into the
    /// pack. Any other value is refused.
    #[arg(long)]
    pub peers: Option<String>,
    /// An effort value sent verbatim (excludes --effort).
    #[arg(long, default_value = "")]
    pub native_effort: String,
    /// Refuse a run inside the provider's declared peak window.
    #[arg(long)]
    pub off_peak_only: bool,
    /// Skip the availability preflight (then warn).
    #[arg(long)]
    pub skip_preflight: bool,
    /// Spend a protected reviewer's reserve: seat it even when its budget hold would hold it back
    /// (single and panel). Without it a held protected entry is kept for acceptance / core-contract.
    #[arg(long)]
    pub spend_reserve: bool,
    /// A per-run `-c key=value` override (repeatable); identity/effort keys are refused.
    #[arg(long)]
    pub codex_config: Vec<String>,
    /// output-schema | prompt-only (empty = the caps-v1 default for the endpoint).
    #[arg(long, default_value = "")]
    pub schema_transport: String,
    /// One format-repair turn if the reply is not valid JSON (0|1; default 1).
    #[arg(long, default_value_t = 1)]
    pub format_retry: i64,
    /// Print the plan and exit; a dry run writes nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// Telemetry for this run: on | off; it wins over CODEX_CONSULT_TELEMETRY (unset: on). Empty =
    /// the environment decides. A panel passes it to its members.
    #[arg(long, default_value = "")]
    pub telemetry: String,
    /// The coordinator's brief prefix: its briefs are handoffs/<NN>-<prefix>-<slug>.md (a
    /// lowercase slug). Empty = CODEX_CONSULT_BRIEF_PREFIX, else claude. A reply prefix of the
    /// bridge (codex, agy, muse, claudecode, http) is refused before anything starts.
    #[arg(long, default_value = "")]
    pub brief_prefix: String,

    // --- parsed-but-refused (engine scope M2d / panel M4 / detach R12) ---
    /// codex | agy | muse | http.
    #[arg(long, default_value = "")]
    pub engine: String,
    /// A non-codex engine launcher path (M2d).
    #[arg(long, default_value = "")]
    pub engine_exe: String,
    /// agy denial retry (M2d).
    #[arg(long, default_value_t = 1)]
    pub denial_retry: i64,
    /// muse max model steps (M2d). `allow_hyphen_values` so a negative value reaches the
    /// validator (which refuses it) instead of clap rejecting `-3` as an unknown flag.
    #[arg(long, allow_hyphen_values = true, default_value_t = 0)]
    pub max_model_steps: i64,
    /// Run every available roster reviewer as a panel (needs a roster; not with
    /// --provider/--thread/--mode resume).
    #[arg(long)]
    pub panel: bool,
    /// Panel including weighty entries (forces size 0; not with --panel-size).
    #[arg(long)]
    pub panel_all: bool,
    /// Panel concurrency: 0 = no cap, 1 = strictly sequential, k = at most k at once.
    #[arg(long, allow_hyphen_values = true)]
    pub panel_concurrency: Option<i64>,
    /// The number of panel seats (0 = the purpose default; not with --panel-all).
    #[arg(long, allow_hyphen_values = true)]
    pub panel_size: Option<i64>,
    /// Seat order: routed (default, a seeded weighted draw) or roster.
    #[arg(long, default_value = "")]
    pub panel_order: String,
    /// The panel draw nonce (else CODEX_CONSULT_TEST_PANEL_SEED, else today's UTC date).
    #[arg(long, default_value = "")]
    pub panel_seed: String,
    /// A required reviewer matcher (#n, a label, or `<provider> :: <model> [engine]`);
    /// repeatable. `--require none` alone drops the roster's requirement.
    #[arg(long)]
    pub require: Vec<String>,
    /// One role assigned to every panel member (in the prompt after the ask).
    #[arg(long, default_value = "")]
    pub role: String,
    /// Roles assigned to panel seats by seat order and willingness (repeatable).
    #[arg(long)]
    pub roles: Vec<String>,
    /// A topic tag for routing/rating (repeatable).
    #[arg(long)]
    pub topic: Vec<String>,
    /// INTERNAL: the base64 member spec a panel run hands each seat's child process. Never
    /// passed by hand.
    #[arg(long, default_value = "", hide = true)]
    pub panel_spec: String,
    /// INTERNAL: a file that holds the member spec (the value `--panel-spec` takes). A panel run
    /// hands the spec over this way: with the prior findings as shown it does not fit on a command
    /// line (Windows: 32 767 characters, os error 206). Never passed by hand.
    #[arg(long, default_value = "", hide = true)]
    pub panel_spec_file: String,
    /// Run the consultation in a background process and return at once (R12).
    #[arg(long)]
    pub detach: bool,
    /// Print the detached runs of the task (R12).
    #[arg(long)]
    pub status: bool,
    /// The detach id (or its beginning) for --status/--wait (R12).
    #[arg(long, default_value = "")]
    pub id: String,
    /// INTERNAL: the background process of --detach; never pass it yourself (R12).
    #[arg(long, default_value = "", hide = true)]
    pub detach_id: String,
    /// Reserved (R12).
    #[arg(long)]
    pub list: bool,
    /// Wait until the detached run(s) of the task are done, then print as --status (R12).
    #[arg(long)]
    pub wait: bool,
    /// --wait's timeout in seconds (0 = the run's own budget) (R12). `Option` so an explicit
    /// `--wait-timeout-sec 0` is distinguishable from the default (it is refused).
    #[arg(long, allow_hyphen_values = true)]
    pub wait_timeout_sec: Option<i64>,
    /// With --status: delete the files of old done/died detached runs (R12).
    #[arg(long)]
    pub prune: bool,
    /// (wave 26b, D10) Stop one running member of the task by its handoff number (needs --member).
    #[arg(long)]
    pub kick: bool,
    /// (0.3.1) End a detached run (--id), or one member of it (--member), whatever it is doing:
    /// its reservation is released and its throwaway worktree removed.
    #[arg(long)]
    pub cancel: bool,
    /// (0.3.1) List the secret-shaped values in the records of --task (without it: of every task) by file,
    /// line and kind, never the value; exit 1 when there are any.
    #[arg(long)]
    pub scan_secrets: bool,
    /// (0.3.1) With --scan-secrets: take them out, in place.
    #[arg(long)]
    pub fix: bool,
    /// (wave 26b, D10) The handoff number (NN) --kick or --cancel acts on.
    #[arg(long, default_value = "")]
    pub member: String,
}

/// Run one consultation and return the process exit code.
pub fn run(args: ConsultArgs) -> i32 {
    // (wave 27, R13 D5) -Explain: the one form without -Task.
    if let Some(name) = &args.explain {
        let raw: Vec<String> = std::env::args().skip(2).collect();
        return crate::consult::explain::run(name, &crate::consult::explain::other_flags(&raw));
    }
    // (0.2.16, W1-2) inside a reviewer or worker child (or a throwaway reviewer worktree) only the
    // read-only forms run: a child never starts a consultation or a panel. (F04) The same
    // predicate the binary checks before the dispatch.
    if let Some(code) = args.child_gate().refuse() {
        return code;
    }
    if args.fix && !args.scan_secrets {
        eprintln!("codex-consult: --fix goes with --scan-secrets.");
        return 1;
    }
    if args.scan_secrets
        && (args.status || args.wait || args.cancel || args.kick || args.detach || args.dry_run)
    {
        eprintln!("codex-consult: --scan-secrets goes with --task, --collab-dir and --fix only.");
        return 1;
    }
    // (0.3.1) a listing, a wait or a stop starts nothing, so a bad pattern does not keep it back; the files
    // of a dead run are then not cleaned, and its record stays ([`crate::consult::scrub::dead_run`])
    if args.status || args.wait || args.cancel || args.kick {
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let repo_root = crate::providers::resolve_repo_root(&cwd);
        let _ = crate::pack::clean::install(&repo_root, &[]);
    } else if let Some(code) = super::know_secrets("codex-consult", &[&args.key_env]) {
        return code;
    }
    if args.scan_secrets {
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let repo_root = crate::providers::resolve_repo_root(&cwd);
        let collab = crate::providers::resolve_collab_root(&repo_root, &args.collab_dir);
        return crate::consult::scrub::scan(&repo_root, &collab, args.task.trim(), args.fix);
    }
    // Every other form needs -Task (the plugin refuses instead of prompting).
    if args.task.trim().is_empty() {
        eprintln!("codex-consult: -Task <id> is required (a slug: the task directory <CollabDir>/<id>/); the one form without it is -Explain coordinate|consult|providers.");
        return 1;
    }
    // (R17) the run's telemetry switch: on | off or nothing - refused before anything starts.
    let tele = args.telemetry.trim().to_ascii_lowercase();
    if !tele.is_empty() && tele != "on" && tele != "off" {
        println!("codex-consult: -Telemetry must be on or off (got '{tele}'); leave it out for CODEX_CONSULT_TELEMETRY (unset: on).");
        return 1;
    }
    // Whether the user actually passed --continue-sec (clap can't tell a default -1 from an
    // explicit -1; treat any value != -1 as given, and -1 as the default sentinel).
    let continue_sec_given = args.continue_sec != -1;
    let stall_sec_given = args.stall_sec != -1;
    let panel_concurrency_given = args.panel_concurrency.is_some();
    let panel_size_given = args.panel_size.is_some();
    let id_given = !args.id.is_empty();
    let wait_timeout_sec_given = args.wait_timeout_sec.is_some();
    let opts = Options {
        task: args.task,
        collab_dir: args.collab_dir,
        mode: args.mode,
        thread: args.thread,
        brief: args.brief,
        prompt: args.prompt,
        model: args.model,
        purpose: args.purpose,
        effort: args.effort,
        sandbox: args.sandbox,
        max_words: args.max_words,
        timeout_sec: args.timeout_sec,
        continue_sec: args.continue_sec,
        continue_sec_given,
        stall_sec: args.stall_sec,
        stall_sec_given,
        budget: args.budget,
        budget_source: String::new(),
        range: args.range,
        rev: args.rev,
        diff: args.diff,
        diff_tracked_only: args.diff_tracked_only,
        diff_untracked: args.diff_untracked,
        reply_name: args.reply_name,
        artifacts: args.artifact,
        raw: args.raw,
        codex_exe: args.codex_exe,
        provider: args.provider,
        key_env: args.key_env,
        base_url: args.base_url,
        pack_budget: args.pack_budget,
        peer: args.peer,
        peers: args.peers,
        native_effort: args.native_effort,
        off_peak_only: args.off_peak_only,
        skip_preflight: args.skip_preflight,
        spend_reserve: args.spend_reserve,
        codex_config: args.codex_config,
        schema_transport: args.schema_transport,
        telemetry: match args.telemetry.trim().to_ascii_lowercase().as_str() {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        },
        format_retry: args.format_retry,
        dry_run: args.dry_run,
        engine: args.engine,
        engine_exe: args.engine_exe,
        denial_retry: args.denial_retry,
        max_model_steps: args.max_model_steps,
        panel: args.panel,
        panel_all: args.panel_all,
        panel_concurrency: args.panel_concurrency.unwrap_or(0),
        panel_concurrency_given,
        panel_size: args.panel_size.unwrap_or(0),
        panel_size_given,
        panel_order: args.panel_order,
        panel_seed: args.panel_seed,
        require: args.require,
        role: args.role,
        roles: args.roles,
        topic: args.topic,
        panel_spec: member_spec_arg(&args.panel_spec, &args.panel_spec_file),
        detach: args.detach,
        status: args.status,
        id: args.id,
        id_given,
        detach_id: args.detach_id,
        list: args.list,
        wait: args.wait,
        wait_timeout_sec: args.wait_timeout_sec.unwrap_or(0),
        wait_timeout_sec_given,
        prune: args.prune,
        kick: args.kick,
        cancel: args.cancel,
        member: args.member,
        brief_prefix: args.brief_prefix,
        drawn: None,
        drawn_panel: None,
    };
    crate::consult::run(opts)
}

/// (0.2.16, W1-2) Whether this `c3 consult` only reads, so the run guard lets it through inside a
/// child: `--status` (the listing) or `--dry-run` (the plan: no engine turn, nothing written) -
/// never together with `--wait` (refused inside a child like the MCP server's `c3_status` wait),
/// `--prune` (deletes files), `--kick` / `--member` (stops a member), `--detach` or an internal
/// form (`--detach-id`, `--panel-spec`, `--panel-spec-file` run a consultation).
fn reads_only(a: &ConsultArgs) -> bool {
    let writes = a.wait
        || a.prune
        || a.kick
        || a.cancel
        // it changes nothing without --fix, but tells where keys lie
        || a.scan_secrets
        || !a.member.is_empty()
        || a.detach
        || !a.detach_id.is_empty()
        || !a.panel_spec.is_empty()
        || !a.panel_spec_file.is_empty();
    !writes && (a.status || a.dry_run)
}

impl ConsultArgs {
    /// (0.2.16, F04) This form inside a child ([`super::ChildGate`]): `--explain` (it prints a
    /// skill and runs nothing else) and the plan of a `--dry-run` are local reads, the listing
    /// `--status` is the MCP server's `c3_status`; everything else - a run, a panel, `--wait`,
    /// `--prune`, `--kick`/`--member`, `--detach` and the internal forms - is refused as
    /// `codex-consult`. The binary and [`run`] both ask it.
    pub fn child_gate(&self) -> super::ChildGate {
        if self.explain.is_some() {
            super::ChildGate::LocalRead
        } else if !reads_only(self) {
            super::ChildGate::Refused("codex-consult")
        } else if self.status {
            super::ChildGate::Mcp("c3_status")
        } else {
            super::ChildGate::LocalRead
        }
    }
}

/// The member spec a panel run handed this process: the `--panel-spec` value, or the contents of
/// `--panel-spec-file`. A file that cannot be read (or is empty) yields a value
/// `MemberSpec::from_wire` refuses, so the member ends with the usual "-PanelSpec ... could not be
/// read" refusal instead of running as a single consultation.
fn member_spec_arg(inline: &str, file: &str) -> String {
    if file.is_empty() {
        return inline.to_string();
    }
    match std::fs::read_to_string(file) {
        Ok(text) if !text.trim().is_empty() => text.trim().to_string(),
        Ok(_) => "!the member spec file is empty".to_string(),
        Err(e) => format!(
            "!the member spec file could not be read: {}",
            c3_core::one_line(&e.to_string())
        ),
    }
}

#[cfg(test)]
mod reads_only_tests {
    use super::{reads_only, ConsultArgs};

    // (0.2.16, W1-2) The forms a child may still run: the listing and the plan, nothing that waits,
    // deletes, stops, detaches or is internal.
    #[test]
    fn only_the_listing_and_the_plan_read_only() {
        let base = || ConsultArgs {
            task: "t".into(),
            ..Default::default()
        };
        assert!(!reads_only(&base()));
        assert!(reads_only(&ConsultArgs {
            status: true,
            ..base()
        }));
        assert!(reads_only(&ConsultArgs {
            dry_run: true,
            panel: true,
            ..base()
        }));
        for a in [
            ConsultArgs {
                status: true,
                wait: true,
                ..base()
            },
            ConsultArgs {
                status: true,
                prune: true,
                ..base()
            },
            ConsultArgs {
                status: true,
                kick: true,
                ..base()
            },
            ConsultArgs {
                status: true,
                cancel: true,
                ..base()
            },
            ConsultArgs {
                status: true,
                member: "02".into(),
                ..base()
            },
            ConsultArgs {
                dry_run: true,
                detach: true,
                ..base()
            },
            ConsultArgs {
                dry_run: true,
                detach_id: "x".into(),
                ..base()
            },
            ConsultArgs {
                dry_run: true,
                panel_spec: "x".into(),
                ..base()
            },
            ConsultArgs {
                status: true,
                panel_spec_file: "x".into(),
                ..base()
            },
            ConsultArgs {
                wait: true,
                ..base()
            },
        ] {
            assert!(!reads_only(&a), "{a:?}");
        }
    }
}

#[cfg(test)]
mod member_spec_arg_tests {
    use super::member_spec_arg;

    /// (0.2.5) The member spec travels in a file; a large one comes back byte for byte, and a
    /// missing or empty file is never taken for "no spec" (which would run a single consultation).
    #[test]
    fn the_member_spec_is_read_from_its_file() {
        let dir = std::env::temp_dir().join(format!(
            "c3-spec-arg-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let big = "QUJD".repeat(60_000); // 240 000 characters: far past a command line
        let file = dir.join("member.spec");
        std::fs::write(&file, format!("{big}\n")).unwrap();
        assert_eq!(member_spec_arg("", &file.to_string_lossy()), big);
        // the file wins over an inline value; without a file the inline value is used
        assert_eq!(member_spec_arg("inline", &file.to_string_lossy()), big);
        assert_eq!(member_spec_arg("inline", ""), "inline");
        assert_eq!(member_spec_arg("", ""), "");
        // an empty or missing file is a spec that cannot be read, never an absent one
        std::fs::write(&file, "  \n").unwrap();
        assert!(member_spec_arg("", &file.to_string_lossy()).starts_with('!'));
        let missing = dir.join("none.spec");
        let got = member_spec_arg("", &missing.to_string_lossy());
        assert!(got.starts_with('!'), "{got}");
        assert!(crate::panel::member::MemberSpec::from_wire(&got).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

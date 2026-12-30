//! `c3 work` — one worker run (`docs/work-mode.md`): a roster model as an ordinary
//! coding worker. The flags map one-to-one onto [`crate::work::Options`]; the guards
//! (roster selection, prompt cap, allow list) live in [`crate::work`].

use clap::Args;

use crate::work::Options;

/// Arguments of `c3 work`. `--task` is required by every form; `--brief`/`--provider`
/// by a run (`--status`/`--wait` read the records only, `--detach-id` is internal).
#[derive(Args, Debug)]
pub struct WorkArgs {
    /// The task slug (letters, digits, dot, dash, underscore): the collab dir's task.
    #[arg(long, default_value = "")]
    pub task: String,
    /// The brief file (repo-relative or absolute); c3 never writes briefs.
    #[arg(long, default_value = "")]
    pub brief: String,
    /// The roster label of the worker (engine claude, role "worker").
    #[arg(long, default_value = "")]
    pub provider: String,
    /// The model id ("" = the roster entry's model, same endpoint).
    #[arg(long, default_value = "")]
    pub model: String,
    /// Extra ask text appended to the prompt after the brief.
    #[arg(long, default_value = "")]
    pub prompt: String,
    /// low | medium | high | xhigh ("" = send none).
    #[arg(long, default_value = "")]
    pub effort: String,
    /// The turn cap (0 = 80).
    #[arg(long, default_value_t = 0)]
    pub max_turns: i64,
    /// The run timeout in seconds (0 = 3600).
    #[arg(long, default_value_t = 0)]
    pub timeout_sec: i64,
    /// A Claude Code --allowedTools pattern (repeatable; "" list = the cargo defaults).
    /// A pattern naming git is refused: a worker never commits.
    #[arg(long = "allow", value_name = "PATTERN")]
    pub allow: Vec<String>,
    /// Where work runs are stored; a relative path resolves against the repo root.
    #[arg(long, default_value = ".collab")]
    pub collab_dir: String,
    /// Start the run in the background and print the come-back commands.
    #[arg(long)]
    pub detach: bool,
    /// Print the work runs of the task (exit 0 done, 1 died/timed out, 2 running).
    #[arg(long)]
    pub status: bool,
    /// Wait until the task's work runs are done, then print as --status.
    #[arg(long)]
    pub wait: bool,
    /// The work run id (or its beginning) --status/--wait narrows to.
    #[arg(long, default_value = "")]
    pub id: String,
    /// --wait's timeout in seconds (0 = the run's own budget).
    #[arg(long)]
    pub wait_timeout_sec: Option<i64>,
    /// Resume a quota/timeout run's child in the same session. Optionally takes the run id (or its
    /// beginning); without one the task's single resumable run, or the one --id names.
    #[arg(long, num_args = 0..=1, default_missing_value = "")]
    pub resume: Option<String>,
    /// Wake a waiting_quota run's sleeper now (it resumes at once), or resume a foreground quota
    /// run directly. Narrow with --id when the task has more than one.
    #[arg(long)]
    pub kick: bool,
    /// The resume window in seconds when the provider gives no reset time (0 = the roster entry's
    /// ext.quota_window_sec, else 18000 = 5 h).
    #[arg(long)]
    pub quota_window_sec: Option<i64>,
    /// How many times a run may be resumed before it needs a human (0 = 3).
    #[arg(long)]
    pub max_resumes: Option<i64>,
    /// Lift the allow-list grammar (accept every --allow pattern) and permit the muse worker's
    /// --disable-sandbox. Recorded in run.json as unrestricted: true.
    #[arg(long)]
    pub unrestricted: bool,
    /// The run writes tests for another author's change (only "tests"): the change is inlined
    /// into the prompt, the test-path defaults join --scope. Refused on the muse worker.
    #[arg(long, default_value = "")]
    pub role: String,
    /// With --role tests: the work run of this task whose patch.diff is tested; without it, the
    /// working tree's change against HEAD (the coordinator's own code).
    #[arg(long, default_value = "")]
    pub of: String,
    /// A glob of the paths the run may change (repeatable), checked after the run: a file
    /// outside it is listed as OUT OF SCOPE and the run exits 1.
    #[arg(long)]
    pub scope: Vec<String>,
    /// Run the worker inside a retained isolated git worktree under temp (copied dirty overlay);
    /// requires --apply or --discard afterwards to land or drop changes.
    #[arg(long)]
    pub isolate: bool,
    /// Apply an isolated worker run's changes into the live checkout (transactional + journaled).
    #[arg(long)]
    pub apply: bool,
    /// Revert a previously applied isolated worker run using its backup journal.
    #[arg(long)]
    pub revert: bool,
    /// Discard an unapplied isolated worker run and delete its retained worktree.
    #[arg(long)]
    pub discard: bool,
    /// Required reason for --discard (operator | superseded | bad_code | tampered | check_failed | out_of_scope).
    #[arg(long, default_value = "")]
    pub discard_reason: String,
    /// Close a run whose launch was interrupted (needs --id): looks for a worker it may have left,
    /// refuses while there is one, else records the run as died; then --discard removes it.
    #[arg(long)]
    pub reconcile: bool,
    /// With --reconcile: you looked yourself, and no worker of the run is left. Only asked for where
    /// the search cannot show it (on Linux and macOS: whenever the ledger does not name the worker);
    /// a process that IS found, or a live coordinator, still refuses.
    #[arg(long)]
    pub confirm_no_worker: bool,
    /// With --apply --id <run>: the code that the refusal of a run marked tampered printed. It says
    /// that every change it listed is your own; the run then goes through all other checks of
    /// --apply (a skipped or stopped --check is run once first). Not for git hooks, snapshot errors
    /// or unattributed changes; never offered through MCP.
    #[arg(long, value_name = "CODE")]
    pub own_changes: Option<String>,
    /// Your own word on a finished run, with --id and --reason: as_asked (taken as it came),
    /// corrected (you had to correct it), redone (you did it yourself). Kept beside the facts; it decides
    /// nothing. Refused for a run without a result. Marking again replaces the mark.
    #[arg(long, value_name = "STEP")]
    pub mark: Option<String>,
    /// With --mark: why, in one line (at most 280 characters, no secrets).
    #[arg(long, default_value = "")]
    pub reason: String,
    /// Post-run verification gate command (and optional pre-run baseline check).
    #[arg(long, default_value = "")]
    pub check: String,
    /// Maximum bounded self-fix retries when --check fails (capped at 3).
    #[arg(long, default_value_t = 0)]
    pub max_self_fix: u32,
    /// Emit compact machine-readable JSON for --status/--wait.
    #[arg(long)]
    pub json: bool,
    /// Task category kept with the run's record (e.g. bugfix, feature, refactor, test, docs).
    #[arg(long, default_value = "")]
    pub task_kind: String,
    /// Each worker's own record from the existing `run.json` files: applied, reverted, discarded,
    /// reworked, without an answer. No ranking: every worker had other tasks. (`--arena` is the old
    /// name; the reviewers' arena is `c3 arena`.)
    #[arg(long = "record", visible_alias = "arena")]
    pub arena: bool,
    /// Recommend the cheapest healthy worker tier from the workers' records and the health state.
    #[arg(long)]
    pub recommend: bool,
    /// Read the task's cross-lab pointer-only collaboration board.
    #[arg(long)]
    pub board_read: bool,
    /// Post a pointer-only message to the task's cross-lab collaboration board.
    #[arg(long)]
    pub board_post: bool,
    /// Mark a board message id (e.g. B001) resolved.
    #[arg(long, default_value = "")]
    pub board_resolve: String,
    /// Board message kind (interface | note | question | answer | blocker | handoff).
    #[arg(long, default_value = "note")]
    pub board_kind: String,
    /// Target recipient label for --board-post (default "all").
    #[arg(long, default_value = "all")]
    pub board_to: String,
    /// Author label for --board-post / --board-resolve (default "coordinator").
    #[arg(long, default_value = "coordinator")]
    pub board_author: String,
    /// Short redacted summary (<= 280 chars) for --board-post.
    #[arg(long, default_value = "")]
    pub board_summary: String,
    /// Repo-relative file/line pointer for --board-post (repeatable).
    #[arg(long = "board-pointer", value_name = "PATH")]
    pub board_pointer: Vec<String>,
    /// Optional parent board message id (e.g. B001) when posting an answer/reply.
    #[arg(long, default_value = "")]
    pub board_reply_to: String,
    /// Override the task board round cap (1..=12; default 6) when posting.
    #[arg(long)]
    pub board_max_rounds: Option<usize>,
    /// INTERNAL: the background process of --detach; never pass it yourself.
    #[arg(long, default_value = "", hide = true)]
    pub detach_id: String,
}

impl WorkArgs {
    /// (0.2.16, F04) This form inside a child ([`super::ChildGate`]): only `--status` without
    /// mutations/waits/resumes/apply/revert/discard/reconcile is a local read; everything else is refused as `c3 work`.
    pub fn child_gate(&self) -> super::ChildGate {
        if self.status
            && !self.wait
            && !self.apply
            && !self.revert
            && !self.discard
            && !self.reconcile
            && self.own_changes.is_none()
            && self.mark.is_none()
            && self.resume.is_none()
            && !self.kick
            && !self.board_read
            && !self.board_post
            && self.board_resolve.trim().is_empty()
            && !self.arena
            && !self.recommend
        {
            super::ChildGate::LocalRead
        } else {
            super::ChildGate::Refused("c3 work")
        }
    }

    /// The forms that print the workers' records or the board and change nothing. A child is refused them all the
    /// same ([`Self::child_gate`]), so that answer does not tell.
    pub fn only_prints_records(&self) -> bool {
        self.arena
            || self.recommend
            || (self.board_read && !self.board_post && self.board_resolve.trim().is_empty())
    }
}

pub fn run(args: WorkArgs) -> i32 {
    // (0.2.16, W1-2) inside a reviewer or worker child (or a throwaway reviewer worktree) only the
    // listing runs (`--status` without `--wait`): a child never starts, resumes or kicks a worker.
    // (F04) The same predicate the binary checks before the dispatch.
    if let Some(code) = args.child_gate().refuse() {
        return code;
    }
    // (0.4.0) `--kick` resumes a run in this very process when no sleeper is left; a listing or a wait writes
    // down a run it finds dead
    if !args.kick && (args.status || args.wait) {
        super::know_secrets_if_usable();
    } else if args.kick || !args.only_prints_records() {
        if let Some(code) = super::know_secrets("c3 work", &[]) {
            return code;
        }
    }
    let resume_present = args.resume.is_some();
    let resume_id = args.resume.unwrap_or_default();
    // --id wins; otherwise the id (or prefix) given to --resume narrows the run.
    let id = if !args.id.trim().is_empty() {
        args.id
    } else {
        resume_id
    };
    crate::work::run(Options {
        task: args.task,
        brief: args.brief,
        provider: args.provider,
        model: args.model,
        prompt: args.prompt,
        effort: args.effort,
        max_turns: args.max_turns,
        timeout_sec: args.timeout_sec,
        allow: args.allow,
        collab_dir: args.collab_dir,
        detach: args.detach,
        status: args.status,
        wait: args.wait,
        id,
        wait_timeout_sec: args.wait_timeout_sec.unwrap_or(0),
        wait_timeout_sec_given: args.wait_timeout_sec.is_some(),
        detach_id: args.detach_id,
        resume: resume_present,
        kick: args.kick,
        quota_window_sec: args.quota_window_sec.unwrap_or(0),
        max_resumes: args.max_resumes.unwrap_or(0),
        unrestricted: args.unrestricted,
        role: args.role,
        of: args.of,
        scope: args.scope,
        isolate: args.isolate,
        apply: args.apply,
        revert: args.revert,
        discard: args.discard,
        discard_reason: args.discard_reason,
        reconcile: args.reconcile,
        confirm_no_worker: args.confirm_no_worker,
        own_changes: args.own_changes,
        mark: args.mark,
        reason: args.reason,
        check: args.check,
        max_self_fix: args.max_self_fix,
        json: args.json,
        task_kind: args.task_kind,
        board_read: args.board_read,
        board_post: args.board_post,
        board_resolve: args.board_resolve,
        board_kind: args.board_kind,
        board_to: args.board_to,
        board_author: args.board_author,
        board_summary: args.board_summary,
        board_pointer: args.board_pointer,
        board_reply_to: args.board_reply_to,
        board_max_rounds: args.board_max_rounds,
        arena: args.arena,
        recommend: args.recommend,
    })
}

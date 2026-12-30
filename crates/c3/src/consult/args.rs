//! Argument validation and the self-contained resolutions (`codex-consult.ps1:838-1105`).
//!
//! These are the checks and defaults that do not need the resolved identity, the config or
//! the roster: the purpose/effort/sandbox/mode value sets, the `-Range` purpose gate and
//! single-revision refusal, `-NativeEffort` excluding `-Effort`, `-Thread` needing a mode,
//! `-FormatRetry`/`-DenialRetry` bounds, `-SchemaTransport` value + `-Raw` exclusion, the
//! `-CodexConfig` identity-key refusals (via [`c3_core::roster::convert_from_codex_config_items`]),
//! the per-purpose word/timeout defaults and the continuation budget. Refusals carry the
//! plugin's exact wording; each is a usage error (exit 1).
//!
//! The engine-specific refusals for `--engine agy|muse`, `--panel*`, `--denial-retry`,
//! `--max-model-steps`, `--engine-exe` and the reserved detach flags are handled here too,
//! refused with a clear milestone note (agy/muse land in M2d, panel in M4, detach in R12).

use super::effort::LEVELS;
use super::prompt::presets;

/// (0.3.1) The reviewer a bare detached run was given by its launcher. The background takes it and
/// never draws again: a second draw a few seconds later may see other quota windows and marks.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DrawnReviewer {
    pub position: i64,
    pub provider: String,
    pub model: String,
    pub engine: String,
    /// The reviewers passed over (provider, model, engine, reason).
    pub skipped: Vec<(String, String, String, String)>,
    /// The lines the launcher printed about the draw; the background's log repeats them.
    pub lines: Vec<String>,
    /// The mode the draw left (`new` when the task's previous reviewer could not be continued).
    pub mode: String,
}

/// The plain options a `c3 consult` invocation carries (filled from clap in `cli::consult`).
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub task: String,
    pub collab_dir: String,
    pub mode: String,
    pub thread: String,
    pub brief: String,
    pub prompt: String,
    pub model: String,
    pub purpose: String,
    pub effort: String,
    pub sandbox: String,
    pub max_words: i64,
    pub timeout_sec: i64,
    /// The raw `--continue-sec`; the default sentinel is `-1`.
    pub continue_sec: i64,
    /// Whether `--continue-sec` was given explicitly (a negative value is then a refusal).
    pub continue_sec_given: bool,
    /// (wave 26b, D12) `--stall-sec`: the stall cut in seconds (`0` = off). The default sentinel
    /// is `-1` (= the roster entry's `stall_sec`, else 900, or 1800 at effort max / xhigh).
    pub stall_sec: i64,
    /// Whether `--stall-sec` was given explicitly (a negative value other than the sentinel is a
    /// refusal; an explicit value wins over the roster's `stall_sec`).
    pub stall_sec_given: bool,
    /// (wave 8 = plugin wave 30, T15) `--budget <percent>`: the share of the 5-hour window at which
    /// a codex run's main turn is stopped (`0` = off); `None` = `CODEX_CONSULT_QUOTA_BUDGET`, else 90.
    pub budget: Option<i64>,
    /// (wave 8) A panel member's budget source (the panel run's resolved one); `""` otherwise.
    pub budget_source: String,
    pub range: String,
    /// (B1) `--rev <rev>`: the reviewer runs in a throwaway detached worktree of that revision (the
    /// brief and the task's handoffs staged into it); empty = the live tree as today (the kimi
    /// engine and a claude diff-review / acceptance still get a frozen worktree of HEAD).
    pub rev: String,
    /// (B1) `--diff <range>`: `git diff <range>` (a single revision: against the working tree,
    /// (0.2.5 R8) new files only with `--diff-untracked`) is written into the task's handoffs as a
    /// patch the prompt names.
    pub diff: String,
    /// (0.2.5 D1) `--diff-tracked-only`: a one-revision `--diff` leaves the untracked files out -
    /// (0.2.5 R8) the default, which the flag only names.
    pub diff_tracked_only: bool,
    /// (0.2.5 R8) `--diff-untracked`: a one-revision `--diff` carries the untracked files too.
    pub diff_untracked: bool,
    pub reply_name: String,
    pub artifacts: Vec<String>,
    pub raw: bool,
    pub codex_exe: String,
    pub provider: String,
    /// (M7b-b) `--key-env <NAME>`: the environment variable the http engine's key is read from
    /// on a direct `--engine http` run (empty = the OpenRouter default). The key value is never
    /// a flag or a config value. Ignored by the other engines.
    pub key_env: String,
    /// (M7b-b) `--base-url <https url>`: the http engine's API base on a direct `--engine http`
    /// run (empty = the OpenRouter default). Must be `https://`. Ignored by the other engines.
    pub base_url: String,
    /// (M7b-b, S6) `--pack-budget <n>`: the http reviewer pack's periphery budget in tokens
    /// (`0..=200000`; `0` = no periphery). `-1` = not given (the roster entry's `pack_tokens`,
    /// else the default 12000). Wins over the roster. Ignored by the other engines.
    pub pack_budget: i64,
    /// (M11, --engine http) `--peer <name>` federation peers to bring into the reviewer pack
    /// (repeatable). Refused for codex/agy/muse (they read the repository through their own tools).
    pub peer: Vec<String>,
    /// (M11, --engine http) `--peers all`: every peer this project may use in packs. Any other
    /// value is refused.
    pub peers: Option<String>,
    pub native_effort: String,
    pub off_peak_only: bool,
    pub skip_preflight: bool,
    /// (0.2.4, reviewer-protection) `--spend-reserve`: seat a protected reviewer even when its
    /// budget reserve would hold it back (single and panel).
    pub spend_reserve: bool,
    pub codex_config: Vec<String>,
    pub schema_transport: String,
    /// Telemetry `--telemetry on|off`: `Some(false)` for off, `Some(true)` for on, `None`
    /// when the flag was absent (env `CODEX_CONSULT_TELEMETRY=off` disables regardless).
    pub telemetry: Option<bool>,
    /// `--format-retry` as an integer 0|1 (default 1).
    pub format_retry: i64,
    pub dry_run: bool,

    // Parsed-but-refused surface (see module docs).
    pub engine: String,
    pub engine_exe: String,
    /// `--denial-retry` value (0|1; default 1). Meaningful for the agy engine; the dry-run
    /// block prints its state. Codex/muse ignore it.
    pub denial_retry: i64,
    pub max_model_steps: i64,
    pub panel: bool,
    pub panel_all: bool,
    /// `-PanelConcurrency` (0 = no cap; 1 = strictly sequential; k = at most k at once).
    pub panel_concurrency: i64,
    pub panel_concurrency_given: bool,
    /// `-PanelSize` (0 = the purpose default).
    pub panel_size: i64,
    pub panel_size_given: bool,
    /// `-PanelOrder` (`routed` | `roster`; empty = the default `routed`).
    pub panel_order: String,
    /// `-PanelSeed` (the draw nonce; empty = env/date).
    pub panel_seed: String,
    /// `-Require` matchers (repeatable; `none` alone drops the roster requirement).
    pub require: Vec<String>,
    /// `-Role` (one role for every member).
    pub role: String,
    /// `-Roles` (roles assigned by score rank and willingness; repeatable).
    pub roles: Vec<String>,
    /// `-Topic` tags (repeatable; used by routing and rating).
    pub topic: Vec<String>,
    /// `-PanelSpec` (INTERNAL): the base64 member spec a panel run hands each seat.
    pub panel_spec: String,
    pub detach: bool,
    pub status: bool,
    /// `--id <id8>`: the detach id (or its beginning) for `--status`/`--wait`.
    pub id: String,
    pub id_given: bool,
    /// `--detach-id <guid>` (INTERNAL): the background process of `--detach`.
    pub detach_id: String,
    pub list: bool,
    pub wait: bool,
    pub wait_timeout_sec: i64,
    pub wait_timeout_sec_given: bool,
    pub prune: bool,
    /// (wave 26b, D10) `--kick`: stop one running member of the task by its handoff number.
    pub kick: bool,
    /// (0.3.1) `--cancel`: end a detached run, or one of its members, in any state.
    pub cancel: bool,
    /// (wave 26b, D10) `--member <NN>`: the handoff number `--kick` acts on.
    pub member: String,
    /// (wave 27, R13 D6) `--brief-prefix <slug>`: the coordinator's brief prefix
    /// (`handoffs/<NN>-<prefix>-<slug>.md`); empty = `CODEX_CONSULT_BRIEF_PREFIX`, else `claude`.
    pub brief_prefix: String,
    /// (0.3.1) INTERNAL: a bare detached run's reviewer, as its launcher drew it.
    pub drawn: Option<DrawnReviewer>,
    /// (0.3.1) INTERNAL: a detached panel's seats, reserve and draw record, as its launcher drew them.
    pub drawn_panel: Option<crate::panel::plan::PanelRoutingResult>,
}

/// The self-contained resolutions after validation succeeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// `-Raw` after the chore fold (`-Purpose chore` forces raw).
    pub raw: bool,
    pub max_words: u32,
    pub timeout_sec: i64,
    /// `purpose` | `explicit`.
    pub timeout_source: String,
    pub continue_sec: i64,
    /// (wave 26b, D12) The stall cut in seconds for this run (`0` = off). This is the
    /// `--stall-sec` value when given, else the default `900`; a roster entry's `stall_sec`
    /// overrides the default in `orchestrate` (which knows the matched entry).
    pub stall_sec: i64,
    /// Whether `--stall-sec` was given explicitly (the roster override only applies when not).
    pub stall_given: bool,
    /// (wave 8 = plugin wave 30) The run's quota budget (percent, 0 = off) and its source.
    pub budget: c3_core::quota::Budget,
    /// Whether a format-repair turn is enabled for this run.
    pub repair_enabled: bool,
    /// The `output-schema`|`prompt-only` override (empty = caps-v1 default).
    pub transport_override: String,
    /// The expanded `-c` items (identity/effort keys already refused).
    pub extra_config: Vec<String>,
    /// The verdict rule phrase for the resolved purpose.
    pub verdict_rule: String,
    pub purpose_label: String,
    /// (wave 26, R14-R16) `-Topic` canonical (`ConvertTo-SlugList`: lower-cased, deduped).
    pub topics: Vec<String>,
    /// (wave 26, D8) `-Role` canonical (one slug, lower-cased; `""` without one).
    pub role: String,
    /// (wave 26, D8) `-Roles` canonical (slugs, lower-cased, deduped).
    pub roles: Vec<String>,
    /// (wave 27, R13 D6) The coordinator's brief prefix ([`resolve_brief_prefix`]).
    pub brief_prefix: String,
    /// Where it came from: `-BriefPrefix`, `CODEX_CONSULT_BRIEF_PREFIX` or `the default`.
    pub brief_prefix_source: String,
}

impl Resolved {
    /// Put the canonical companions (`-Topic`, `-Role`, `-Roles`) back on the options the run
    /// carries on (the panel, a member, the dry run and the ledger read them from there).
    pub fn apply_companions(&self, o: &mut Options) {
        o.topic = self.topics.clone();
        o.role = self.role.clone();
        o.roles = self.roles.clone();
    }
}

const VALID_SANDBOXES: [&str; 2] = ["read-only", "workspace-write"];
const RANGE_PURPOSES: [&str; 2] = ["diff-review", "acceptance"];

fn is_slug(s: &str) -> bool {
    c3_core::task_slug::is_slug(s)
}

/// Validate the options and compute the self-contained resolutions. `Err` is a refusal
/// message to print (exit 1); the message text matches the plugin's `Stop-WithError`.
pub fn validate(o: &Options, home_dir: Option<&str>) -> Result<Resolved, String> {
    // `-Engine`, `-EngineExe`, `-DenialRetry` and `-MaxModelSteps` are engine-aware from M2d on
    // (engine selection, the capability refusals and the `-EngineExe` binding live in
    // `orchestrate::build_context`, after the roster fixes the engine). The only self-contained
    // check here is `-MaxModelSteps`'s sign (`codex-consult.ps1:1770`).
    if o.max_model_steps < 0 {
        return Err(format!(
            "-MaxModelSteps must be a positive integer (got {}); omit it for the muse CLI's own default.",
            o.max_model_steps
        ));
    }
    // Value sets and bounds (plugin order).
    if !o.effort.is_empty() && !LEVELS.contains(&o.effort.as_str()) {
        return Err(format!(
            "-Effort must be one of: {} (got '{}').",
            LEVELS.join(", "),
            o.effort
        ));
    }
    if !o.purpose.is_empty() && !presets::VALID.contains(&o.purpose.as_str()) {
        return Err(format!(
            "-Purpose must be one of: {} (got '{}').",
            presets::VALID.join(", "),
            o.purpose
        ));
    }
    if o.max_words < 0 {
        return Err(format!(
            "-MaxWords must be greater than 0 (got {}).",
            o.max_words
        ));
    }
    if o.timeout_sec < 0 {
        return Err(format!(
            "-TimeoutSec must be greater than 0 (got {}).",
            o.timeout_sec
        ));
    }
    if o.continue_sec_given && o.continue_sec < 0 {
        return Err(format!(
            "-ContinueSec must be 0 (no continuation after a timeout kill) or a number of seconds (got {}).",
            o.continue_sec
        ));
    }
    // (wave 26b, D12) -StallSec: 0 = off, else seconds without an event; a negative value refused.
    if o.stall_sec_given && o.stall_sec < 0 {
        return Err(format!(
            "-StallSec must be 0 (no stall cut) or a number of seconds without an event (got {}).",
            o.stall_sec
        ));
    }
    // (wave 8 = plugin wave 30, T15) -Budget: the share of the 5-hour window at which a codex run's
    // main turn is stopped; unset = CODEX_CONSULT_QUOTA_BUDGET, else 90; 0 = off (a panel member gets
    // the panel run's)
    let budget = resolve_run_budget(o)?;
    if !o.range.is_empty() && !RANGE_PURPOSES.contains(&o.purpose.as_str()) {
        return Err(format!(
            "-Range goes with -Purpose diff-review or acceptance (got {}): it sizes a review of that range.",
            if o.purpose.is_empty() {
                "no -Purpose".to_string()
            } else {
                format!("-Purpose {}", o.purpose)
            }
        ));
    }
    if !o.range.is_empty() && !is_range_pair(&o.range) {
        return Err(format!(
            "-Range '{}' must be a two-point range (base..head or base...head); a single revision would measure the working tree.",
            o.range
        ));
    }
    // (B1) -Rev / -Diff: the syntax here (one token, never read as an option); whether git knows
    // the revision is checked in `orchestrate::build_context`, before anything starts. (R5, F19-5)
    // The same functions check the MCP tool's `rev` / `diff` before it starts anything.
    if !o.rev.is_empty() {
        super::reviewed::check_rev_value(&o.rev)?;
    }
    if !o.diff.is_empty() {
        super::reviewed::parse_diff_spec(&o.diff)?;
    }
    // (0.2.5) both reach git after `--end-of-options` (git 2.30): an older git refuses here, before
    // anything starts, instead of failing inside git
    if !o.rev.is_empty() || !o.diff.is_empty() {
        if let Some(p) = crate::setup::doctor::git_version_problem() {
            let flag = if o.rev.is_empty() { "-Diff" } else { "-Rev" };
            return Err(format!("{flag} is refused before anything starts: {p}."));
        }
    }
    if o.diff_tracked_only && o.diff.is_empty() {
        return Err("--diff-tracked-only goes with --diff (it leaves the untracked files out of a one-revision patch).".into());
    }
    if o.diff_untracked && o.diff.is_empty() {
        return Err("--diff-untracked goes with --diff (it carries the untracked files in a one-revision patch).".into());
    }
    if o.diff_untracked && o.diff_tracked_only {
        return Err(
            "--diff-untracked and --diff-tracked-only contradict each other (give one).".into(),
        );
    }
    if o.sandbox == "danger-full-access" {
        return Err("-Sandbox danger-full-access is refused: consultations run without write access to your machine.".into());
    }
    if !o.sandbox.is_empty() && !VALID_SANDBOXES.contains(&o.sandbox.as_str()) {
        return Err(format!(
            "-Sandbox must be one of: {} (got '{}').",
            VALID_SANDBOXES.join(", "),
            o.sandbox
        ));
    }
    if !o.mode.is_empty() && !["new", "resume", "fork"].contains(&o.mode.as_str()) {
        return Err(format!(
            "-Mode must be one of: new, resume, fork (got '{}').",
            o.mode
        ));
    }
    if o.brief.is_empty() && o.prompt.is_empty() {
        return Err("Give at least one of -Brief <path> or -Prompt <text>.".into());
    }
    if !o.reply_name.is_empty() && !is_slug(&o.reply_name) {
        return Err("-ReplyName must be a slug (letters, digits, dot, dash, underscore).".into());
    }
    if o.task.is_empty() || !is_slug(&o.task) {
        return Err("-Task must be a slug (letters, digits, dot, dash, underscore).".into());
    }
    if !o.native_effort.is_empty() {
        if !o.effort.is_empty() {
            return Err("-Effort and -NativeEffort exclude each other: -Effort is mapped through the endpoint's effort vocabulary, -NativeEffort is sent verbatim.".into());
        }
        if !plain_token(&o.native_effort) {
            return Err(format!(
                "-NativeEffort must be a plain token (letters, digits, dot, dash, underscore; got '{}').",
                o.native_effort
            ));
        }
    }
    // Only an EXPLICIT `-Mode new` with `-Thread` is refused here (matching `Select-ParentThread`,
    // `if ($Mode -eq 'new')`); an empty/auto mode with `-Thread` falls through to the parent walk,
    // which defaults the mode to fork.
    if !o.thread.is_empty() && o.mode == "new" {
        return Err(
            "-Thread needs -Mode fork or resume (-Mode new always starts a fresh thread).".into(),
        );
    }

    // Panel surface (`codex-consult.ps1:1803-1823` and the `-Panel` branch 1971-1974). `-Panel`
    // seats roster reviewers, so it takes neither a single reviewer (`-Provider`) nor a thread;
    // its members always fork their own lineage's newest thread. The panel-only options refuse
    // outside a panel; the sizes and the order/seed are validated here (self-contained).
    let panel_run = o.panel || o.panel_all;
    if panel_run {
        if !o.provider.is_empty() {
            return Err("-Panel seats reviewers of the roster and does not take -Provider (for one reviewer, drop -Panel; to insist on one in the panel: -Require).".into());
        }
        if !o.thread.is_empty() {
            return Err("-Panel does not take -Thread: each member forks the newest thread of its own lineage (or starts one).".into());
        }
        if o.mode == "resume" {
            return Err("-Panel does not take -Mode resume: each member forks the newest thread of its own lineage (or starts one); -Mode new starts fresh threads for all.".into());
        }
    }
    if o.panel_concurrency_given && !panel_run {
        return Err("-PanelConcurrency goes with -Panel (or -PanelAll) only.".into());
    }
    if o.panel_concurrency < 0 {
        return Err(format!(
            "-PanelConcurrency must be 0 (no cap) or a positive number (got {}).",
            o.panel_concurrency
        ));
    }
    if !panel_run {
        if o.panel_size_given {
            return Err("-PanelSize goes with -Panel (or -PanelAll) only.".into());
        }
        if !o.panel_order.is_empty() {
            return Err("-PanelOrder goes with -Panel (or -PanelAll) only.".into());
        }
        // (0.2.4, reviewer-protection) -PanelSeed also seeds the bare default's single routed pick,
        // so it is allowed on a non-panel consult (it reproduces that draw); it is simply inert on
        // an explicit --provider / --thread run, which does no draw.
        if !o.roles.is_empty() {
            return Err("-Roles goes with -Panel (or -PanelAll) only.".into());
        }
    }
    if o.panel_size_given {
        if o.panel_all {
            return Err("-PanelSize does not go with -PanelAll: -PanelAll runs every eligible member (drop one of them).".into());
        }
        if o.panel_size < 1 {
            return Err(format!(
                "-PanelSize must be 1 or more (got {}); leave it out for the purpose's size.",
                o.panel_size
            ));
        }
    }
    let panel_order = o.panel_order.trim().to_lowercase();
    if !panel_order.is_empty() && !["roster", "routed"].contains(&panel_order.as_str()) {
        return Err(format!(
            "-PanelOrder must be roster or routed (got '{panel_order}')."
        ));
    }
    let panel_seed = o.panel_seed.trim();
    if !panel_seed.is_empty() && !is_panel_seed(panel_seed) {
        return Err(format!(
            "-PanelSeed must be a number or a token (letters, digits, dot, dash, underscore, colon; got '{panel_seed}')."
        ));
    }
    // (wave 26, R14-R16, D8) the companions: -Topic, -Role, -Roles - lower-cased, slug-checked
    // (`ConvertTo-SlugList`), refused with the plugin's texts.
    let (topics, topic_err) = c3_core::roster::convert_to_slug_list(&o.topic, "-Topic");
    if !topic_err.is_empty() {
        return Err(format!("{topic_err}."));
    }
    let mut role = o.role.trim().to_string();
    let roles_given = o.roles.iter().any(|r| !r.trim().is_empty());
    if !role.is_empty() && roles_given {
        return Err("-Role and -Roles exclude each other: -Role gives the reviewer (every member) one role, -Roles one role per member.".into());
    }
    if !role.is_empty() {
        let (items, err) =
            c3_core::roster::convert_to_slug_list(std::slice::from_ref(&role), "role");
        if !err.is_empty() {
            return Err(format!("-Role: {err}."));
        }
        if items.len() != 1 {
            return Err(
                "-Role takes one role (one role per member: -Panel -Roles <a>,<b>).".into(),
            );
        }
        role = items[0].clone();
    }
    let mut roles: Vec<String> = Vec::new();
    if roles_given {
        let (items, err) = c3_core::roster::convert_to_slug_list(&o.roles, "role");
        if !err.is_empty() {
            return Err(format!("-Roles: {err}."));
        }
        roles = items;
    }
    // (wave 27, R13 D6) the coordinator's brief prefix, refused before anything starts (the dry
    // run too) when it is a reply prefix or not a lowercase slug.
    let env_prefix = std::env::var("CODEX_CONSULT_BRIEF_PREFIX").unwrap_or_default();
    let (brief_prefix, brief_prefix_source) = resolve_brief_prefix(&o.brief_prefix, &env_prefix)?;

    // -CodexConfig expansion + identity/effort-key refusal.
    let (extra_config, cfg_err) =
        c3_core::roster::convert_from_codex_config_items(&o.codex_config, "-CodexConfig", home_dir);
    if !cfg_err.is_empty() {
        return Err(cfg_err);
    }

    // chore folds to raw.
    let raw = o.raw || o.purpose == "chore";

    // -SchemaTransport value + -Raw exclusion. `native` is a valid value here (the agy/muse
    // engines take it; the "for the agy, muse and claude engines" refusal for codex, and the
    // "output-schema is refused" refusal for an engine, live in `orchestrate::build_context`,
    // which knows the selected engine). `codex-consult.ps1:1754`.
    let transport_override = o.schema_transport.trim().to_lowercase();
    if !transport_override.is_empty() {
        if !["output-schema", "prompt-only", "native"].contains(&transport_override.as_str()) {
            return Err(format!(
                "-SchemaTransport must be output-schema or prompt-only (got '{transport_override}'); omit it to use what caps-v1 declares for the endpoint."
            ));
        }
        if raw {
            let chore = if o.purpose == "chore" {
                " (-Purpose chore is a plain-text consultation)"
            } else {
                ""
            };
            return Err(format!(
                "-SchemaTransport does not apply to -Raw{chore} (a raw consultation sends no reply schema)."
            ));
        }
    }

    // -FormatRetry bounds (0|1); off for -Raw/chore.
    if o.format_retry != 0 && o.format_retry != 1 {
        return Err(format!(
            "-FormatRetry must be 0 or 1 (got {}): at most one format-repair turn per consultation.",
            o.format_retry
        ));
    }
    let repair_enabled = o.format_retry == 1 && !raw;

    // Timeout / continuation defaults.
    let (timeout_sec, timeout_source) = if o.timeout_sec == 0 {
        (presets::timeout(&o.purpose), "purpose".to_string())
    } else {
        (o.timeout_sec, "explicit".to_string())
    };
    let continue_sec = if o.continue_sec < 0 {
        timeout_sec.min(900)
    } else {
        o.continue_sec
    };
    // (wave 26b, D12) the stall baseline: an explicit --stall-sec, else 900 (the roster entry's
    // stall_sec overrides this default in orchestrate).
    let (stall_sec, stall_given) = if o.stall_sec_given {
        (o.stall_sec, true)
    } else {
        (900, false)
    };

    let max_words = if o.max_words > 0 {
        o.max_words as u32
    } else {
        presets::words(&o.purpose)
    };

    Ok(Resolved {
        raw,
        max_words,
        timeout_sec,
        timeout_source,
        continue_sec,
        stall_sec,
        stall_given,
        budget,
        repair_enabled,
        transport_override,
        extra_config,
        verdict_rule: presets::verdict_rule(&o.purpose).to_string(),
        purpose_label: if o.purpose.is_empty() {
            "none".to_string()
        } else {
            o.purpose.clone()
        },
        topics,
        role,
        roles,
        brief_prefix,
        brief_prefix_source,
    })
}

/// (wave 8 = plugin wave 30) The run's quota budget: a panel member's from the panel run (its
/// percent and source), else `--budget` / `CODEX_CONSULT_QUOTA_BUDGET`. (0.3.1) Without either nothing
/// stops a run that has started: it goes on to the vendor's own limit (the plugin: 90 percent).
pub fn resolve_run_budget(o: &Options) -> Result<c3_core::quota::Budget, String> {
    if !o.budget_source.is_empty() {
        if let Some(b) = o.budget.filter(|b| *b >= 0) {
            return Ok(c3_core::quota::Budget {
                percent: b,
                source: o.budget_source.clone(),
            });
        }
    }
    let env = std::env::var("CODEX_CONSULT_QUOTA_BUDGET").ok();
    let mut b = c3_core::quota::resolve_budget(o.budget, env.as_deref())?;
    if b.source == "default" && !c3_core::spelling::plugin() {
        b.percent = 0;
    }
    Ok(b)
}

/// The bridge's reply prefixes - every engine's handoff file prefix (`codex`, `agy`, `muse`,
/// `claudecode`, and C3's `http`): the names `handoffs/<NN>-<prefix>-<slug>.*` of a reply.
pub fn reply_prefixes() -> Vec<&'static str> {
    c3_core::lineage::ALL_ENGINE_NAMES
        .iter()
        .filter_map(|n| c3_core::lineage::engine_spec(n).map(|s| s.prefix))
        .collect()
}

/// (wave 27, R13 D6) The coordinator's brief prefix (`codex-consult.ps1`: `-BriefPrefix`, else
/// `CODEX_CONSULT_BRIEF_PREFIX`, else `claude`), trimmed: `(prefix, source)`. A reply prefix of the
/// bridge is refused (a brief named like a reply would read as the reviewer's), and so is a value
/// that is not a lowercase slug (a letter, then letters, digits or dashes; at most 32 characters).
/// `Err` is the plugin's `Stop-WithError` text.
pub fn resolve_brief_prefix(flag: &str, env: &str) -> Result<(String, String), String> {
    let mut prefix = flag.trim().to_string();
    let mut source = "-BriefPrefix";
    if prefix.is_empty() {
        prefix = env.trim().to_string();
        source = "CODEX_CONSULT_BRIEF_PREFIX";
        if prefix.is_empty() {
            prefix = "claude".to_string();
            source = "the default";
        }
    }
    let replies = reply_prefixes();
    if replies.contains(&prefix.as_str()) {
        return Err(format!(
            "the brief prefix '{prefix}' ({source}) is a reply prefix: the bridge names its replies handoffs/<NN>-<{}>-<slug>.*; give the coordinator's briefs a prefix of their own (the default: claude); nothing was started.",
            replies.join("|")
        ));
    }
    let slug = regex::Regex::new(r"^[a-z][a-z0-9-]{0,31}$").unwrap();
    if !slug.is_match(&prefix) {
        return Err(format!(
            "the brief prefix '{prefix}' ({source}) must be a lowercase slug (a letter, then letters, digits or dashes; at most 32 characters); nothing was started."
        ));
    }
    Ok((prefix, source.to_string()))
}

/// A `-Range` is a two-point range (`a..b` / `a...b`) with both endpoints present.
fn is_range_pair(spec: &str) -> bool {
    // The plugin refuses a single revision (no `..`) and `HEAD` alone.
    let sep = if spec.contains("...") {
        "..."
    } else if spec.contains("..") {
        ".."
    } else {
        return false;
    };
    let mut parts = spec.splitn(2, sep);
    let a = parts.next().unwrap_or("").trim();
    let b = parts.next().unwrap_or("").trim();
    !a.is_empty() && !b.is_empty()
}

/// A `-PanelSeed` token (`^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$`).
fn is_panel_seed(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    if !bytes[0].is_ascii_alphanumeric() {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|&c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b':' | b'-'))
}

fn plain_token(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_opts() -> Options {
        Options {
            task: "t".into(),
            collab_dir: ".collab".into(),
            prompt: "x".into(),
            format_retry: 1,
            continue_sec: -1,
            ..Default::default()
        }
    }

    #[test]
    fn happy_defaults() {
        let r = validate(&ok_opts(), None).unwrap();
        assert!(!r.raw);
        assert_eq!(r.max_words, 700);
        assert_eq!(r.timeout_sec, 2400); // no purpose → 2400
        assert_eq!(r.timeout_source, "purpose");
        assert_eq!(r.continue_sec, 900);
        assert!(r.repair_enabled);
        assert_eq!(r.verdict_rule, "ADVISE");
    }

    #[test]
    fn purpose_defaults_flow() {
        let mut o = ok_opts();
        o.purpose = "acceptance".into();
        let r = validate(&o, None).unwrap();
        assert_eq!(r.timeout_sec, 3600);
        assert_eq!(r.max_words, 900);
        assert_eq!(r.verdict_rule, "ACCEPT, HOLD or REJECT");
    }

    #[test]
    fn chore_folds_to_raw_and_disables_repair() {
        let mut o = ok_opts();
        o.purpose = "chore".into();
        let r = validate(&o, None).unwrap();
        assert!(r.raw);
        assert!(!r.repair_enabled);
        assert_eq!(r.timeout_sec, 600);
    }

    #[test]
    fn explicit_timeout_and_continue() {
        let mut o = ok_opts();
        o.timeout_sec = 120;
        o.continue_sec = 0;
        o.continue_sec_given = true;
        let r = validate(&o, None).unwrap();
        assert_eq!(r.timeout_source, "explicit");
        assert_eq!(r.continue_sec, 0);
    }

    #[test]
    fn refusals() {
        let bad = |mut f: Box<dyn FnMut(&mut Options)>| {
            let mut o = ok_opts();
            f(&mut o);
            validate(&o, None).unwrap_err()
        };
        assert!(bad(Box::new(|o| o.purpose = "nope".into())).contains("-Purpose must be one of"));
        assert!(bad(Box::new(|o| o.sandbox = "danger-full-access".into()))
            .contains("danger-full-access is refused"));
        assert!(bad(Box::new(|o| {
            o.native_effort = "high".into();
            o.effort = "low".into();
        }))
        .contains("exclude each other"));
        assert!(bad(Box::new(|o| {
            o.thread = "abc".into();
            o.mode = "new".into();
        }))
        .contains("-Thread needs -Mode fork or resume"));
        assert!(bad(Box::new(|o| {
            o.range = "HEAD".into();
            o.purpose = "diff-review".into();
        }))
        .contains("two-point range"));
        assert!(bad(Box::new(|o| o.range = "a..b".into())).contains("-Range goes with -Purpose"));
        assert!(bad(Box::new(|o| o.format_retry = 2)).contains("-FormatRetry must be 0 or 1"));
        assert!(bad(Box::new(|o| {
            o.raw = true;
            o.schema_transport = "prompt-only".into();
        }))
        .contains("-SchemaTransport does not apply to -Raw"));
        assert!(bad(Box::new(
            |o| o.codex_config = vec!["model_provider=x".into()]
        ))
        .contains("part of the reviewer identity"));
        assert!(bad(Box::new(|o| o.max_model_steps = -3)).contains("must be a positive integer"));
        // Panel combos (self-contained refusals).
        assert!(bad(Box::new(|o| {
            o.panel = true;
            o.provider = "openai".into();
        }))
        .contains("does not take -Provider"));
        assert!(bad(Box::new(|o| {
            o.panel = true;
            o.thread = "abc".into();
        }))
        .contains("-Panel does not take -Thread"));
        assert!(bad(Box::new(|o| {
            o.panel = true;
            o.mode = "resume".into();
        }))
        .contains("does not take -Mode resume"));
        assert!(bad(Box::new(|o| {
            o.panel = true;
            o.panel_all = true;
            o.panel_size = 3;
            o.panel_size_given = true;
        }))
        .contains("does not go with -PanelAll"));
        assert!(bad(Box::new(|o| {
            o.panel = true;
            o.panel_size = 0;
            o.panel_size_given = true;
        }))
        .contains("-PanelSize must be 1 or more"));
        assert!(bad(Box::new(|o| {
            o.panel = true;
            o.panel_order = "sideways".into();
        }))
        .contains("-PanelOrder must be roster or routed"));
        assert!(bad(Box::new(|o| {
            o.panel_size = 2;
            o.panel_size_given = true;
        }))
        .contains("-PanelSize goes with -Panel"));
        assert!(bad(Box::new(|o| {
            o.panel = true;
            o.panel_concurrency = -2;
            o.panel_concurrency_given = true;
        }))
        .contains("-PanelConcurrency must be 0"));
    }

    /// (wave 27, R13 D6) the brief prefix: the flag, else the variable, else `claude`; a reply
    /// prefix (every engine's) and a non-slug refused with the plugin's texts.
    #[test]
    fn brief_prefix_resolution_and_refusals() {
        assert_eq!(
            resolve_brief_prefix("", "").unwrap(),
            ("claude".to_string(), "the default".to_string())
        );
        assert_eq!(
            resolve_brief_prefix("", " codexhost ").unwrap(),
            (
                "codexhost".to_string(),
                "CODEX_CONSULT_BRIEF_PREFIX".to_string()
            )
        );
        assert_eq!(
            resolve_brief_prefix("lead-2", "codexhost").unwrap(),
            ("lead-2".to_string(), "-BriefPrefix".to_string())
        );
        for p in [
            "codex",
            "agy",
            "muse",
            "claudecode",
            "grok",
            "kimi",
            "vibe",
            "mcode",
            "zcode",
            "mimo",
            "qwen",
            "http",
        ] {
            let e = resolve_brief_prefix(p, "").unwrap_err();
            assert!(
                e.starts_with(&format!(
                    "the brief prefix '{p}' (-BriefPrefix) is a reply prefix: the bridge names its replies handoffs/<NN>-<codex|agy|muse|claudecode|grok|kimi|vibe|mcode|zcode|mimo|qwen|http>-<slug>.*; give the coordinator's briefs a prefix of their own (the default: claude); nothing was started."
                )),
                "{e}"
            );
        }
        let e = resolve_brief_prefix("", "agy").unwrap_err();
        assert!(
            e.contains("'agy' (CODEX_CONSULT_BRIEF_PREFIX) is a reply prefix"),
            "{e}"
        );
        for bad in ["Bad_Prefix", "1abc", "a b", &"a".repeat(33)] {
            let e = resolve_brief_prefix(bad, "").unwrap_err();
            assert_eq!(
                e,
                format!("the brief prefix '{bad}' (-BriefPrefix) must be a lowercase slug (a letter, then letters, digits or dashes; at most 32 characters); nothing was started.")
            );
        }
        assert!(resolve_brief_prefix(&"a".repeat(32), "").is_ok());
        // the default is not a reply prefix (the claude engine's replies are `claudecode`)
        assert!(!reply_prefixes().contains(&"claude"));
    }

    #[test]
    fn panel_defaults_pass() {
        let mut o = ok_opts();
        o.panel = true;
        assert!(validate(&o, None).is_ok());
    }

    #[test]
    fn range_pair_detection() {
        assert!(is_range_pair("a..b"));
        assert!(is_range_pair("a...b"));
        assert!(!is_range_pair("HEAD"));
        assert!(!is_range_pair("a.."));
    }
}

//! C3 (Claude Codex Consult) — AI models from other labs for your coding assistant.
//!
//! The consultation bridge: a coordinator (Claude Code, Codex CLI, any shell)
//! asks a roster of read-only reviewers from different labs to look at a
//! one-page brief, records the consultation as files next to the code (the
//! brief, the reply verbatim, a JSON ledger, findings tracked by id) and can
//! run several reviewers as a panel.
//!
//! C3 is the further development of the PowerShell plugin `codex-consult`
//! (github.com/xelth-com/claude-codex-consult); the design of record is
//! `docs/DESIGN.md`. A roster model can also work as a coding worker
//! (`c3 work`).

use clap::{Parser, Subcommand};

use c3::cli::ChildGate;
use c3::providers;

#[derive(Parser)]
#[command(
    name = "c3",
    // `C3_VERSION` is stamped by build.rs: `0.2.3 (035d386)` (`-dirty` when tracked files differ
    // from HEAD at build time), or the plain `CARGO_PKG_VERSION` when git/.git is absent.
    version = env!("C3_VERSION"),
    about = "C3 (Claude Codex Consult) — AI models from other labs for your coding assistant: reviewers, panels and workers",
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
// The `Consult`/`Findings` variants carry the filled clap arg structs (many flags), which
// are larger than the unit variants; boxing a clap `Args` variant is awkward, so the size
// spread is accepted here rather than in the dispatch.
#[allow(clippy::large_enum_variant)]
enum Commands {
    /// List the Codex model providers and whether each one is usable right now.
    Providers(ProvidersArgs),
    /// The roster as a tree of labs and routes; `off` / `on` switches a plan or a label.
    Roster(c3::cli::roster::RosterArgs),
    /// Ask one reviewer for a one-page consultation.
    Consult(c3::cli::consult::ConsultArgs),
    /// Not a command of its own: run a panel with `c3 consult --panel`.
    Panel,
    /// List, move and rate tracked findings.
    Findings(c3::cli::findings::FindingsArgs),
    /// Per-reviewer usefulness scoreboard.
    Scoreboard(c3::cli::scoreboard::ScoreboardArgs),
    /// The reviewers' arena: a rating by the problems the judge proved (workers: `c3 work --record`).
    Arena(c3::cli::arena::ArenaArgs),
    /// A read-only page on this machine: plans, models, what runs, health.
    Dashboard(c3::cli::dashboard::DashboardArgs),
    /// The one-line SessionStart availability summary.
    Hook(c3::cli::hook::HookArgs),
    /// Tell C3's makers of an idea, a fault or a complaint. Shows the exact payload and sends it only
    /// after a yes (or with --yes); prints a public reference.
    #[command(visible_alias = "suggest", aliases = ["feedback", "report", "idea"])]
    Complain(c3::cli::telemetry::ComplainArgs),
    /// Ask the hub to delete what this installation sent - arena votes with the key here, events and
    /// complaints with a complaint's reference; its nightly backups keep it for up to 14 days.
    ForgetMe(c3::cli::telemetry::ForgetMeArgs),
    /// Telemetry on/off status and the instance id.
    Telemetry(c3::cli::telemetry::TelemetryArgs),
    /// Build a reviewer pack for the http engine, with a `.pack.json` sidecar.
    Pack(c3::cli::pack::PackArgs),
    /// Build an explainer pack for one claim.
    Explain(c3::cli::explain::ExplainArgs),
    /// Take a repository snapshot, optionally as a git delta.
    Snapshot(c3::cli::snapshot::SnapshotArgs),
    /// Build or query the code index.
    Index(c3::cli::index::IndexArgs),
    /// Routing: the score table of the next draw, ledger replay, priors and a simulation.
    Router(c3::cli::router::RouterArgs),
    /// Run the stdio MCP server.
    Mcp,
    /// Run a roster model as a coding worker, also isolated with apply and revert (docs/work-mode.md).
    Work(c3::cli::work::WorkArgs),
    /// Commit the task with its report (supervisor-only: workers never call it).
    Finish(c3::cli::finish::FinishArgs),
    /// Mark a task BLOCKED/FAILED (report and journal); no commit.
    Fail(c3::cli::fail::FailArgs),
    /// Edit a `.c3/<NAME>.md` manifest; no git, no snapshot.
    Manifest(c3::cli::manifest::ManifestArgs),
    /// Provision this repository for the C3 workflow (.c3/ manifests, rules, agents, .mcp.json).
    Init(c3::cli::init::InitArgs),
    /// Report the .c3/ folder, stubs, c3 mcp registration, old leftovers and the snapshot size.
    Doctor(c3::cli::doctor::DoctorArgs),
    /// List branches and worktrees with their recorded state; `--set` / `--clear` a state.
    Branches(c3::cli::branches::BranchesArgs),
    /// Snapshot an EXTERNAL directory into `.c3/scouts/` for context.
    Scout(c3::cli::scout::ScoutArgs),
    /// Write the full contents of matching files of THIS repo into `.c3/scouts/`.
    Fetch(c3::cli::fetch::FetchArgs),
    /// Check for a newer C3 release and, only with `--apply`, install it.
    Update(c3::cli::update::UpdateArgs),
    /// Keep the engine CLIs and seated model ids fresh by itself (`--run` / `--dry-run`).
    Maintain(c3::cli::maintain::MaintainArgs),
    /// Budget snapshots for budget-aware routing: `set` / `show`.
    Budget(c3::cli::budget::BudgetArgs),
}

#[derive(Parser)]
struct ProvidersArgs {
    /// Report this provider only (case-sensitive, as in the config); sets the exit code.
    #[arg(long)]
    provider: Option<String>,
    /// Where consultations are stored; a relative path resolves against the repo root.
    #[arg(long, default_value = ".collab")]
    collab_dir: String,
    /// Emit an array of objects instead of the table.
    #[arg(long)]
    json: bool,
    /// Explicit path to the codex launcher (env override: CODEX_CONSULT_EXE).
    #[arg(long)]
    codex_exe: Option<String>,
    /// Explicit path to a non-codex engine launcher (env: CODEX_CONSULT_AGY_EXE / _MUSE_EXE).
    #[arg(long)]
    engine_exe: Option<String>,
    /// No network call at all (an agy sign-in reads "not checked"; muse stays local).
    #[arg(long)]
    no_network: bool,
    /// One line: what is OUT, per roster entry, and how many reviewers are available.
    #[arg(long)]
    short: bool,
}

/// (0.2.16, F04) The run guard's classification of every command, deny by default: inside a
/// reviewer or worker child, or inside a throwaway reviewer worktree, C3 runs only the reading
/// forms it also offers a child over MCP (`c3::mcp::CHILD_READ_ONLY_TOOLS`) and a short list of
/// local status reads; every other form is refused before the dispatch. No catch-all arm: a new
/// command does not build until it is classified here. A command with reading and writing forms
/// answers through its own `child_gate`, which its `run` checks as well.
fn child_gate(command: &Commands) -> ChildGate {
    match command {
        Commands::Providers(_) => ChildGate::Mcp("c3_providers"),
        Commands::Roster(a) => a.child_gate(),
        Commands::Consult(a) => a.child_gate(),
        Commands::Panel => ChildGate::Refused("c3 panel"),
        Commands::Findings(a) => a.child_gate(),
        Commands::Scoreboard(_) => ChildGate::Mcp("c3_scoreboard"),
        Commands::Arena(a) => a.child_gate(),
        Commands::Dashboard(a) => a.child_gate(),
        Commands::Hook(_) => ChildGate::SelfHandled,
        Commands::Complain(_) => ChildGate::Refused("c3 complain"),
        Commands::ForgetMe(_) => ChildGate::Refused("c3 forget-me"),
        Commands::Telemetry(a) => a.child_gate(),
        Commands::Pack(_) => ChildGate::Refused("c3 pack"),
        Commands::Explain(_) => ChildGate::Refused("c3 explain"),
        Commands::Snapshot(_) => ChildGate::Refused("c3 snapshot"),
        Commands::Index(a) => a.child_gate(),
        Commands::Router(a) => a.child_gate(),
        Commands::Mcp => ChildGate::SelfHandled,
        Commands::Work(a) => a.child_gate(),
        Commands::Finish(_) => ChildGate::Refused("c3 finish"),
        Commands::Fail(_) => ChildGate::Refused("c3 fail"),
        Commands::Manifest(_) => ChildGate::Refused("c3 manifest"),
        Commands::Init(_) => ChildGate::Refused("c3 init"),
        Commands::Doctor(_) => ChildGate::SelfHandled,
        Commands::Branches(a) => a.child_gate(),
        Commands::Scout(_) => ChildGate::Refused("c3 scout"),
        Commands::Fetch(_) => ChildGate::Refused("c3 fetch"),
        Commands::Update(a) => a.child_gate(),
        Commands::Maintain(a) => a.child_gate(),
        Commands::Budget(a) => a.child_gate(),
    }
}

/// The exit code of a reading command that was cut off because its reader has gone: what a shell shows for
/// a program that a closed pipe ended (128 + SIGPIPE). Never 0: for some of them (`--status`) 0 is an answer.
const READER_GONE: i32 = 141;

/// Whether a command only reads: the forms a child may run, the listings of the workers' records and the
/// board, and `c3 doctor` without `--fix`.
fn only_reads(command: &Commands) -> bool {
    matches!(
        child_gate(command),
        ChildGate::Mcp(_) | ChildGate::LocalRead
    ) || matches!(command, Commands::Work(a) if a.only_prints_records())
        || matches!(command, Commands::Doctor(a) if !a.fix)
}

/// What a panic says. A command that only reads and whose reader closed the pipe (`c3 arena | head`)
/// ends quietly with [`READER_GONE`], like any other tool in a pipe; every other command unwinds as before, so that
/// it cleans up. After an internal error the last line says how to report it.
fn set_panic_hook(only_reads: bool) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let text = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("");
        let reader_gone = c3::cli::reader_is_gone(text);
        if reader_gone && only_reads {
            std::process::exit(READER_GONE);
        }
        default(info);
        if !reader_gone {
            if let Some(line) = c3::cli::fault_hint() {
                use std::io::Write;
                let _ = writeln!(std::io::stderr(), "{line}");
            }
        }
    }));
}

fn main() {
    let cli = Cli::parse();
    set_panic_hook(cli.command.as_ref().is_some_and(only_reads));
    // (0.2.16, F04) deny by default: a writing form inside a reviewer or worker child (or a
    // throwaway reviewer worktree) is refused here, before anything starts; C3's own maintenance
    // role passes, as in every command's own check
    if let Some(ChildGate::Refused(tool)) = cli.command.as_ref().map(child_gate) {
        if let Some(code) = c3::cli::refuse_in_child(tool) {
            std::process::exit(code);
        }
    }
    // (0.3.1) what these commands write or send is redacted with this machine's keys and the project's
    // patterns too; `c3 consult` and `c3 work` do it themselves, for the forms that start something
    if let Some(ChildGate::Refused(tool)) = cli
        .command
        .as_ref()
        .filter(|c| {
            matches!(
                c,
                Commands::Pack(_)
                    | Commands::Explain(_)
                    | Commands::Snapshot(_)
                    | Commands::Index(_)
                    | Commands::Finish(_)
                    | Commands::Fail(_)
                    | Commands::Scout(_)
                    | Commands::Fetch(_)
                    | Commands::Complain(_)
            )
        })
        .map(child_gate)
    {
        if let Some(code) = c3::cli::know_secrets(tool, &[]) {
            std::process::exit(code);
        }
    }
    // (wave 8 = plugin wave 30) the built-in openai endpoint's live quota windows: the codex home's
    // newest rollout, read while the machine-wide health is on (CODEX_CONSULT_HEALTH not none)
    providers::enable_quota_live_source();
    let code = match cli.command {
        Some(Commands::Providers(a)) => providers::run(providers::Options {
            provider: a.provider.unwrap_or_default(),
            collab_dir: a.collab_dir,
            json: a.json,
            codex_exe: a.codex_exe.unwrap_or_default(),
            engine_exe: a.engine_exe.unwrap_or_default(),
            no_network: a.no_network,
            short: a.short,
        }),
        Some(Commands::Roster(a)) => c3::cli::roster::run(a),
        Some(Commands::Consult(a)) => c3::cli::consult::run(a),
        Some(Commands::Panel) => {
            eprintln!("c3 panel: run a panel with `c3 consult --panel` (see `c3 consult --help`)");
            2
        }
        Some(Commands::Findings(a)) => c3::cli::findings::run(a),
        Some(Commands::Scoreboard(a)) => c3::cli::scoreboard::run(a),
        Some(Commands::Arena(a)) => c3::cli::arena::run(a),
        Some(Commands::Dashboard(a)) => c3::cli::dashboard::run(a),
        Some(Commands::Hook(a)) => c3::cli::hook::run(a),
        Some(Commands::Complain(a)) => c3::cli::telemetry::run_complain(a),
        Some(Commands::ForgetMe(a)) => c3::cli::telemetry::run_forget_me(a),
        Some(Commands::Telemetry(a)) => c3::cli::telemetry::run_telemetry(a),
        Some(Commands::Pack(a)) => c3::cli::pack::run(a),
        Some(Commands::Explain(a)) => c3::cli::explain::run(a),
        Some(Commands::Snapshot(a)) => c3::cli::snapshot::run(a),
        Some(Commands::Index(a)) => c3::cli::index::run(a),
        Some(Commands::Router(a)) => c3::cli::router::run(a),
        Some(Commands::Mcp) => c3::cli::mcp::run(),
        Some(Commands::Work(a)) => c3::cli::work::run(a),
        Some(Commands::Finish(a)) => c3::cli::finish::run(a),
        Some(Commands::Fail(a)) => c3::cli::fail::run(a),
        Some(Commands::Manifest(a)) => c3::cli::manifest::run(a),
        Some(Commands::Init(a)) => c3::cli::init::run(a),
        Some(Commands::Doctor(a)) => c3::cli::doctor::run(a),
        Some(Commands::Branches(a)) => c3::cli::branches::run(a),
        Some(Commands::Scout(a)) => c3::cli::scout::run(a),
        Some(Commands::Fetch(a)) => c3::cli::fetch::run(a),
        Some(Commands::Update(a)) => c3::cli::update::run(a),
        Some(Commands::Maintain(a)) => c3::cli::maintain::run(a),
        Some(Commands::Budget(a)) => c3::cli::budget::run(a),
        None => {
            // No subcommand: print help (clap prints to stderr on error; here to stdout).
            use clap::CommandFactory;
            Cli::command().print_help().ok();
            println!();
            0
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod child_gate_tests {
    use super::*;
    use clap::CommandFactory;
    use ChildGate::{LocalRead, Mcp, Refused, SelfHandled};

    /// Every command and its forms, with what the run guard does with it inside a child.
    const FORMS: &[(&[&str], ChildGate)] = &[
        // the CLI forms of the tools the MCP server offers a child
        (&["providers"], Mcp("c3_providers")),
        (
            &["providers", "--json", "--no-network"],
            Mcp("c3_providers"),
        ),
        (&["roster"], Mcp("c3_roster")),
        (&["roster", "openai", "--json"], Mcp("c3_roster")),
        (&["roster", "session", "show"], Mcp("c3_roster")),
        (&["consult", "--task", "t", "--status"], Mcp("c3_status")),
        (&["consult", "--scan-secrets"], Refused("codex-consult")),
        (
            &["consult", "--scan-secrets", "--fix"],
            Refused("codex-consult"),
        ),
        (
            &["findings", "--task", "t", "--list"],
            Mcp("c3_findings_list"),
        ),
        (
            &["findings", "--task", "t", "--stats"],
            Mcp("c3_findings_stats"),
        ),
        (&["scoreboard"], Mcp("c3_scoreboard")),
        (&["telemetry", "status"], Mcp("c3_telemetry_status")),
        (&["telemetry", "--status"], Mcp("c3_telemetry_status")),
        (&["index", "query", "q"], Mcp("c3_index_query")),
        (&["index", "stats"], Mcp("c3_index_stats")),
        (
            &["router", "explain", "--purpose", "diff-review"],
            Mcp("c3_router_explain"),
        ),
        (
            &["router", "replay", "--task", "t"],
            Mcp("c3_router_replay"),
        ),
        // the local status reads
        (&["consult", "--explain", "coordinate"], LocalRead),
        (
            &["consult", "--task", "t", "--dry-run", "--prompt", "x"],
            LocalRead,
        ),
        (&["work", "--task", "t", "--status"], LocalRead),
        (&["index", "peers"], LocalRead),
        (&["maintain"], LocalRead),
        (&["budget", "show"], LocalRead),
        (&["branches"], LocalRead),
        (&["arena"], LocalRead),
        (&["arena", "--task", "t", "--json", "--cases"], LocalRead),
        (&["arena", "--sent"], LocalRead),
        (&["dashboard", "--once", "--json"], LocalRead),
        // the commands that keep their own hands off
        (&["hook"], SelfHandled),
        (&["hook", "--host", "codex"], SelfHandled),
        (&["doctor"], SelfHandled),
        (&["doctor", "--fix"], SelfHandled),
        (&["mcp"], SelfHandled),
        // everything else is refused
        (
            &["consult", "--task", "t", "--prompt", "x"],
            Refused("codex-consult"),
        ),
        (
            &["consult", "--task", "t", "--panel", "--brief", "b.md"],
            Refused("codex-consult"),
        ),
        (
            &["consult", "--task", "t", "--detach", "--prompt", "x"],
            Refused("codex-consult"),
        ),
        (
            &["consult", "--task", "t", "--status", "--wait"],
            Refused("codex-consult"),
        ),
        (
            &["consult", "--task", "t", "--wait"],
            Refused("codex-consult"),
        ),
        (
            &["consult", "--task", "t", "--status", "--prune"],
            Refused("codex-consult"),
        ),
        (
            &["consult", "--task", "t", "--kick", "--member", "01"],
            Refused("codex-consult"),
        ),
        (
            &["roster", "off", "p", "--why", "w"],
            Refused("c3 roster off/on"),
        ),
        (
            &["roster", "off", "--plan", "p", "--why", "w"],
            Refused("c3 roster off/on"),
        ),
        (
            &["roster", "on", "--label", "l"],
            Refused("c3 roster off/on"),
        ),
        (
            &["roster", "session", "only", "#1"],
            Refused("c3 roster session"),
        ),
        (
            &["roster", "session", "also", "#1"],
            Refused("c3 roster session"),
        ),
        (
            &["roster", "session", "role", "worker", "#1"],
            Refused("c3 roster session"),
        ),
        (
            &["roster", "session", "clear"],
            Refused("c3 roster session"),
        ),
        (
            &["roster", "session", "clear", "--project"],
            Refused("c3 roster session"),
        ),
        (&["panel"], Refused("c3 panel")),
        (
            &[
                "findings", "--task", "t", "--id", "F01-1", "--status", "rejected",
            ],
            Refused("c3 findings"),
        ),
        (
            &["findings", "--task", "t", "--rate", "1", "--useful", "yes"],
            Refused("c3 findings"),
        ),
        (&["complain", "x"], Refused("c3 complain")),
        (&["complain", "--file", "x.md"], Refused("c3 complain")),
        (&["suggest", "--kind", "idea", "x"], Refused("c3 complain")),
        (&["feedback", "x"], Refused("c3 complain")),
        (&["report", "x"], Refused("c3 complain")),
        (&["idea", "x"], Refused("c3 complain")),
        (&["forget-me"], Refused("c3 forget-me")),
        (&["arena", "--forget"], Refused("c3 arena")),
        (&["dashboard"], Refused("c3 dashboard")),
        (&["dashboard", "--open"], Refused("c3 dashboard")),
        (&["dashboard", "--add", "."], Refused("c3 dashboard")),
        (&["arena", "--confirm-github"], Refused("c3 arena")),
        (&["arena", "--forget-github"], Refused("c3 arena")),
        (
            &["telemetry", "--backfill-ratings"],
            Refused("codex-telemetry"),
        ),
        (
            &["telemetry", "--backfill-ratings", "--dry-run"],
            Refused("codex-telemetry"),
        ),
        (&["telemetry", "--flush"], Refused("codex-telemetry")),
        (&["telemetry", "--forget"], Refused("codex-telemetry")),
        (&["telemetry"], Refused("codex-telemetry")),
        (
            &["pack", "--brief", "b.md", "--out", "p.md"],
            Refused("c3 pack"),
        ),
        (&["explain", "--claim", "c"], Refused("c3 explain")),
        (&["snapshot"], Refused("c3 snapshot")),
        (&["index", "build"], Refused("c3 index")),
        (&["index", "rebuild"], Refused("c3 index")),
        (&["index", "embed"], Refused("c3 index")),
        (&["router", "simulate"], Refused("c3 router")),
        (&["router", "priors", "status"], Refused("c3 router")),
        (&["router", "priors", "fetch"], Refused("c3 router")),
        (&["router", "priors", "clear"], Refused("c3 router")),
        (
            &["work", "--task", "t", "--brief", "b.md", "--provider", "p"],
            Refused("c3 work"),
        ),
        (
            &["work", "--task", "t", "--status", "--wait"],
            Refused("c3 work"),
        ),
        (&["work", "--task", "t", "--resume"], Refused("c3 work")),
        (&["work", "--task", "t", "--kick"], Refused("c3 work")),
        (&["work", "--task", "t", "--apply"], Refused("c3 work")),
        (
            &[
                "work",
                "--task",
                "t",
                "--id",
                "01",
                "--apply",
                "--own-changes",
                "0123456789ab",
            ],
            Refused("c3 work"),
        ),
        (
            &["work", "--task", "t", "--status", "--own-changes", "x"],
            Refused("c3 work"),
        ),
        (&["work", "--task", "t", "--revert"], Refused("c3 work")),
        (
            &[
                "work",
                "--task",
                "t",
                "--discard",
                "--discard-reason",
                "operator",
            ],
            Refused("c3 work"),
        ),
        (
            &["work", "--task", "t", "--reconcile", "--id", "01"],
            Refused("c3 work"),
        ),
        (
            &[
                "work",
                "--task",
                "t",
                "--reconcile",
                "--id",
                "01",
                "--confirm-no-worker",
            ],
            Refused("c3 work"),
        ),
        (
            &["work", "--task", "t", "--status", "--reconcile"],
            Refused("c3 work"),
        ),
        (
            &["work", "--task", "t", "--status", "--mark", "redone"],
            Refused("c3 work"),
        ),
        (
            &["work", "--task", "t", "--mark", "redone", "--id", "01"],
            Refused("c3 work"),
        ),
        (&["work", "--task", "t", "--board-read"], Refused("c3 work")),
        (
            &[
                "work",
                "--task",
                "t",
                "--board-post",
                "--board-summary",
                "hi",
            ],
            Refused("c3 work"),
        ),
        (&["work", "--record"], Refused("c3 work")),
        (&["work", "--arena"], Refused("c3 work")),
        (&["work", "--recommend"], Refused("c3 work")),
        (
            &["finish", "--message", "m", "--status", "s"],
            Refused("c3 finish"),
        ),
        (&["fail", "--status", "s"], Refused("c3 fail")),
        (
            &[
                "manifest",
                "--file",
                "ROADMAP.md",
                "--action",
                "replace_file",
                "--content",
                "x",
            ],
            Refused("c3 manifest"),
        ),
        (&["init"], Refused("c3 init")),
        (
            &["branches", "--set", "b", "--state", "work"],
            Refused("c3 branches"),
        ),
        (&["branches", "--clear", "b"], Refused("c3 branches")),
        (
            &["branches", "--record-unknown", "--state", "parked"],
            Refused("c3 branches"),
        ),
        (&["branches", "--default", "main"], Refused("c3 branches")),
        (&["branches", "--close", "b"], Refused("c3 branches")),
        (&["scout", "../elsewhere"], Refused("c3 scout")),
        (&["fetch", "*.rs"], Refused("c3 fetch")),
        (&["update"], Refused("c3 update")),
        (&["update", "--check"], Refused("c3 update")),
        (&["update", "--apply"], Refused("c3 update --apply")),
        (&["maintain", "--run"], Refused("c3 maintain")),
        (&["maintain", "--run", "--dry-run"], Refused("c3 maintain")),
        (&["maintain", "--smoke"], Refused("c3 maintain")),
        (&["maintain", "--models"], Refused("c3 maintain")),
        (
            &[
                "budget",
                "set",
                "p",
                "--used",
                "10%",
                "--resets",
                "2026-12-31",
            ],
            Refused("c3 budget set"),
        ),
    ];

    fn gate(argv: &[&str]) -> ChildGate {
        let cli = Cli::try_parse_from(std::iter::once("c3").chain(argv.iter().copied()))
            .unwrap_or_else(|e| panic!("{argv:?} does not parse: {e}"));
        child_gate(cli.command.as_ref().expect("a subcommand"))
    }

    // (0.2.16, F04) Every form of the table is classified as written there, and every subcommand
    // clap knows is in the table: the match in `child_gate` has no catch-all arm, so a new command
    // does not build unclassified, and this test fails until its forms are listed here as well.
    #[test]
    fn every_command_and_form_is_classified() {
        for (argv, want) in FORMS {
            assert_eq!(gate(argv), *want, "{argv:?}");
        }
        for sc in Cli::command().get_subcommands() {
            let name = sc.get_name();
            assert!(
                FORMS.iter().any(|(argv, _)| argv[0] == name),
                "c3 {name} is missing from the table"
            );
        }
    }

    // (0.2.16, F04) The rule ties the CLI to the MCP server: every tool the server offers a child,
    // run with the argv the server itself builds, is a form the guard lets through under that
    // tool's name; every form the guard calls an MCP form names a tool the server offers a child;
    // and the local reads beyond that set are exactly the short list below.
    #[test]
    fn the_reading_forms_are_the_child_mcp_tools_and_a_short_list_of_local_reads() {
        let purpose = c3::consult::prompt::presets::VALID[0];
        let sample = serde_json::json!({ "task": "t", "purpose": purpose, "query": "q" });
        for tool in c3::mcp::CHILD_READ_ONLY_TOOLS {
            let argv =
                c3::mcp::child_tool_argv(tool, &sample).unwrap_or_else(|e| panic!("{tool}: {e}"));
            let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
            assert_eq!(gate(&argv), Mcp(tool), "{tool}: {argv:?}");
        }
        for (argv, g) in FORMS {
            if let Mcp(tool) = g {
                assert!(
                    c3::mcp::CHILD_READ_ONLY_TOOLS.contains(tool),
                    "{argv:?} names {tool}, which the MCP server does not offer a child"
                );
            }
        }
        let local: Vec<String> = FORMS
            .iter()
            .filter(|(_, g)| *g == LocalRead)
            .map(|(argv, _)| argv.join(" "))
            .collect();
        assert_eq!(
            local,
            [
                "consult --explain coordinate",
                "consult --task t --dry-run --prompt x",
                "work --task t --status",
                "index peers",
                "maintain",
                "budget show",
                "branches",
                "arena",
                "arena --task t --json --cases",
                "arena --sent",
                "dashboard --once --json",
            ]
        );
        let self_handled: Vec<&str> = FORMS
            .iter()
            .filter(|(_, g)| *g == SelfHandled)
            .map(|(argv, _)| argv[0])
            .collect();
        assert_eq!(self_handled, ["hook", "hook", "doctor", "doctor", "mcp"]);
    }
}

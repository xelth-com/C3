//! `c3 findings` — list, move and rate tracked findings (milestone 3). The
//! argument surface mirrors `codex-findings.ps1` (see `docs/port/cli-surface.md`);
//! the logic lives in [`crate::findings_tool`].
//!
//! Note: the reference `codex-findings.ps1` has no `-Json` switch (confirmed against its
//! whole param block; see `docs/port/cli-surface.md` open question 1), so this faithful
//! port does not add one either.

use clap::Args;

/// Arguments of `c3 findings`.
#[derive(Args, Debug, Default)]
pub struct FindingsArgs {
    /// The task slug.
    #[arg(long)]
    pub task: String,

    /// Where consultations are stored. Relative paths resolve against the git repo root.
    #[arg(long, default_value = ".collab")]
    pub collab_dir: String,

    /// Print open findings (proposed | implemented).
    #[arg(long)]
    pub list: bool,

    /// With `--list`, print every finding.
    #[arg(long)]
    pub all: bool,

    /// One line per consultation from `sessions.json`, with its findings by status.
    #[arg(long)]
    pub stats: bool,

    /// Finding id (`F<NN>-<k>`) whose status to set with `--status`.
    #[arg(long, default_value = "")]
    pub id: String,

    /// proposed | implemented | verified | rejected | wontfix | superseded.
    #[arg(long, default_value = "")]
    pub status: String,

    /// Why (required for `rejected` and for a reopen to `proposed`).
    #[arg(long, default_value = "")]
    pub note: String,

    /// What was run / where the proof is (required for `verified` and `--severity`).
    #[arg(long, default_value = "")]
    pub evidence: String,

    /// The severity the judge confirmed by a check: blocker | major | minor | note (with
    /// `--evidence`), or none to take it back (with `--note`). With `--id`, alone or with
    /// `--status`; at the canonical finding, not on a rejected one. The arena counts only judged
    /// problems (`c3 arena`).
    #[arg(long, default_value = "")]
    pub severity: String,

    /// Canonical finding id this finding duplicates (with `--id`); a judged severity moves there.
    #[arg(long, default_value = "")]
    pub same_as: String,

    /// Orthogonal Defect Classification tag (`checking | interface | algorithm | assignment | timing | build | docs | security | performance`).
    #[arg(long, default_value = "")]
    pub odc: String,

    /// Consultation n (a ledger entry of the task) to mark with `--useful`.
    #[arg(long)]
    pub rate: Option<i64>,

    /// yes | partly | no — the judge's mark for the consultation `--rate` names.
    #[arg(long, default_value = "")]
    pub useful: String,

    /// (R24) on | off for this `--rate`: its ONE anonymised rating event; empty =
    /// `CODEX_CONSULT_TELEMETRY` (unset: on). Only with `--rate`.
    #[arg(long, default_value = "")]
    pub telemetry: String,
}

/// Run the findings tool and return the process exit code. (0.2.16, F02-1) Inside a reviewer or
/// worker child (or a throwaway reviewer worktree) only the reading forms run - `--list` and
/// `--stats`, which the tool takes first; a status move (`--id`/`--status`) or a `--rate` writes the
/// task's records and is refused.
pub fn run(args: FindingsArgs) -> i32 {
    if let Some(code) = args.child_gate().refuse() {
        return code;
    }
    crate::findings_tool::run(args)
}

impl FindingsArgs {
    /// (0.2.16, F04) This form inside a child ([`super::ChildGate`]): `--list` and `--stats` are
    /// the MCP server's `c3_findings_list` / `c3_findings_stats`; a status move or a `--rate` is
    /// refused as `c3 findings`. The binary and [`run`] both ask it.
    pub fn child_gate(&self) -> super::ChildGate {
        if self.list {
            super::ChildGate::Mcp("c3_findings_list")
        } else if self.stats {
            super::ChildGate::Mcp("c3_findings_stats")
        } else {
            super::ChildGate::Refused("c3 findings")
        }
    }
}

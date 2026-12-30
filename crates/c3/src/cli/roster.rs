//! `c3 roster`: the roster as a tree (lab, native route, fallback routes) and the switch that puts a
//! plan or a label out of use and back. The work is in [`crate::roster_tree`].

use clap::{Args, Subcommand};

use c3_core::roster::SessionRole;

use crate::roster_session::{self, Change};
use crate::roster_tree::{self, Kind};

/// Arguments of `c3 roster`.
#[derive(Args, Debug)]
#[command(args_conflicts_with_subcommands = true)]
pub struct RosterArgs {
    #[command(subcommand)]
    pub action: Option<RosterAction>,
    /// Show this lab in full: every entry, and since when and why something is off.
    pub lab: Option<String>,
    /// Emit a JSON object instead of the text (every entry, nothing shortened).
    #[arg(long)]
    pub json: bool,
}

/// The writing forms of `c3 roster`.
#[derive(Subcommand, Debug)]
pub enum RosterAction {
    /// Switch every entry of a plan or a label off; the entries keep their positions.
    Off(OffArgs),
    /// Switch a plan or a label on again.
    On(ItemArgs),
    /// Whom this session uses; the roster file stays as it is.
    Session(SessionArgs),
}

/// Arguments of `c3 roster session`.
#[derive(Args, Debug)]
pub struct SessionArgs {
    #[command(subcommand)]
    pub action: SessionAction,
}

/// The forms of `c3 roster session`. A name is `#<n>`, a label or `<label> :: <model>`.
#[derive(Subcommand, Debug)]
pub enum SessionAction {
    /// Use only these (drops an earlier `only` and `also`; the roles stay).
    Only(NamesArgs),
    /// These too; an on-request entry named by `#<n>` or its full name may then be seated.
    Also(NamesArgs),
    /// Only these take this role in this session.
    Role(RoleArgs),
    /// What is in force, and who is left for each role.
    Show(ShowArgs),
    /// End this session's own; without a session id, the one bound to the project.
    Clear(ClearArgs),
}

/// Arguments of `c3 roster session clear`.
#[derive(Args, Debug)]
pub struct ClearArgs {
    /// End the one bound to the project, for every session that uses it.
    #[arg(long)]
    pub project: bool,
}

/// The names of `c3 roster session only` and `also`.
#[derive(Args, Debug)]
pub struct NamesArgs {
    /// Edit the one bound to the project, for every session that uses it.
    #[arg(long)]
    pub project: bool,
    #[arg(required = true)]
    pub names: Vec<String>,
}

/// Arguments of `c3 roster session role`.
#[derive(Args, Debug)]
pub struct RoleArgs {
    /// reviewer, advisor (framing, decision, stuck) or worker (`c3 work`).
    #[arg(value_parser = ["reviewer", "advisor", "worker"])]
    pub role: String,
    /// Edit the one bound to the project, for every session that uses it.
    #[arg(long)]
    pub project: bool,
    #[arg(required = true)]
    pub names: Vec<String>,
}

/// Arguments of `c3 roster session show`.
#[derive(Args, Debug)]
pub struct ShowArgs {
    /// Emit a JSON object instead of the text.
    #[arg(long)]
    pub json: bool,
}

impl SessionAction {
    fn run(&self) -> Result<String, String> {
        match self {
            SessionAction::Only(a) => roster_session::set(Change::Only, &a.names, a.project),
            SessionAction::Also(a) => roster_session::set(Change::Also, &a.names, a.project),
            SessionAction::Role(a) => {
                let role = SessionRole::ALL
                    .into_iter()
                    .find(|r| r.as_str() == a.role)
                    .ok_or_else(|| format!("no role '{}'", a.role))?;
                roster_session::set(Change::Role(role), &a.names, a.project)
            }
            SessionAction::Show(a) => roster_session::show(a.json),
            SessionAction::Clear(a) => roster_session::clear(a.project),
        }
    }
}

/// The name of what is switched.
#[derive(Args, Debug)]
pub struct ItemArgs {
    /// A plan slug or a provider label; --plan or --label when it is both.
    #[arg(required_unless_present_any = ["plan", "label"], conflicts_with_all = ["plan", "label"])]
    pub item: Option<String>,
    /// The plan slug: every entry of that plan.
    #[arg(long, conflicts_with = "label")]
    pub plan: Option<String>,
    /// The provider label: every entry with that label.
    #[arg(long)]
    pub label: Option<String>,
}

/// Arguments of `c3 roster off`.
#[derive(Args, Debug)]
pub struct OffArgs {
    #[command(flatten)]
    pub item: ItemArgs,
    /// Why, in one line; `c3 roster <lab>` shows it with the date.
    #[arg(long)]
    pub why: String,
}

impl RosterArgs {
    /// This form inside a child ([`super::ChildGate`]): the view is a reading form the MCP server
    /// offers a child too, `off` and `on` are refused. The binary and [`run`] both ask it.
    pub fn child_gate(&self) -> super::ChildGate {
        match self.action {
            None
            | Some(RosterAction::Session(SessionArgs {
                action: SessionAction::Show(_),
            })) => super::ChildGate::Mcp("c3_roster"),
            Some(RosterAction::Session(_)) => super::ChildGate::Refused("c3 roster session"),
            Some(_) => super::ChildGate::Refused("c3 roster off/on"),
        }
    }
}

impl ItemArgs {
    fn named(&self) -> (&str, Option<Kind>) {
        match (&self.plan, &self.label, &self.item) {
            (Some(p), _, _) => (p.trim(), Some(Kind::Plan)),
            (_, Some(l), _) => (l.trim(), Some(Kind::Label)),
            (_, _, item) => (item.as_deref().unwrap_or("").trim(), None),
        }
    }
}

/// Run `c3 roster`. Returns the process exit code: 0, or 1 when nothing could be shown or written.
pub fn run(args: RosterArgs) -> i32 {
    if let Some(code) = args.child_gate().refuse() {
        return code;
    }
    let done = match &args.action {
        None => roster_tree::show(args.lab.as_deref(), args.json),
        Some(RosterAction::Off(a)) => {
            let (item, kind) = a.item.named();
            roster_tree::switch(item, kind, Some(&a.why))
        }
        Some(RosterAction::On(a)) => {
            let (item, kind) = a.named();
            roster_tree::switch(item, kind, None)
        }
        Some(RosterAction::Session(a)) => a.action.run(),
    };
    match done {
        Ok(text) => {
            println!("{}", text.trim_end());
            0
        }
        Err(why) => {
            eprintln!("c3 roster: {why}");
            1
        }
    }
}

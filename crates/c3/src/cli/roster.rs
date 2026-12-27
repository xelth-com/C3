//! `c3 roster`: the roster as a tree (lab, native route, fallback routes) and the switch that puts a
//! plan or a label out of use and back. The work is in [`crate::roster_tree`].

use clap::{Args, Subcommand};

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
            None => super::ChildGate::Mcp("c3_roster"),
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

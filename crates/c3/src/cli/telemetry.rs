//! `c3 complain`, `c3 forget-me` and `c3 telemetry` (milestone 5; the plugin's
//! `codex-telemetry.ps1` forms since wave 2). The argument structs and entry points; the logic
//! lives in [`crate::telemetry`].

use std::io::{self, IsTerminal, Write};

use clap::{Args, Subcommand};

use crate::telemetry;
use crate::telemetry::deletion::{Command, Plan, RecordSlot, Request, Salt};
use crate::telemetry::lines::{Line, Said, READ_JUST_NOW};
use crate::telemetry::{votes, Deletion};

/// The name `c3 telemetry` goes by in its lines (the plugin's script).
const TOOL: &str = "codex-telemetry";

/// Arguments of `c3 complain "<text>"`, also `c3 suggest`.
#[derive(Args, Debug, Default)]
pub struct ComplainArgs {
    /// The text, at most 8 KiB (a longer one is refused, not cut). Write it in English, without names
    /// of people or projects and without paths.
    #[arg(conflicts_with = "file")]
    pub text: Option<String>,

    /// Read the text from this file (UTF-8, at most 8 KiB).
    #[arg(long, value_name = "PATH")]
    pub file: Option<std::path::PathBuf>,

    /// What it is; sent as a word in brackets before the text, so that it can be sorted.
    #[arg(long, value_enum)]
    pub kind: Option<ComplaintKind>,

    /// Send without the confirmation prompt. Without a terminal it needs the code that the run without
    /// --yes printed (`--yes <code>`): the code belongs to exactly the payload shown, so a bare --yes or
    /// the code of another payload sends nothing and shows the payload with its code.
    #[arg(long, value_name = "CODE", num_args = 0..=1)]
    #[allow(clippy::option_option)]
    pub yes: Option<Option<String>>,

    /// Where consultations are stored (for the last-run summary). Relative paths resolve
    /// against the git repo root.
    #[arg(long, default_value = ".collab")]
    pub collab_dir: String,
}

/// What a text to C3's makers is.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComplaintKind {
    Idea,
    Fault,
    Complaint,
}

impl ComplaintKind {
    fn word(self) -> &'static str {
        match self {
            ComplaintKind::Idea => "idea",
            ComplaintKind::Fault => "fault",
            ComplaintKind::Complaint => "complaint",
        }
    }
}

impl ComplainArgs {
    /// `--yes "<text>"`, as it was written before 0.2.29: the word after `--yes` is the text, and the yes
    /// is a bare one.
    fn sorted(mut self) -> Self {
        if self.text.is_none() && self.file.is_none() {
            if let Some(Some(word)) = &self.yes {
                self.text = Some(word.clone());
                self.yes = Some(None);
            }
        }
        self
    }
}

/// What the answer to a shown payload is.
#[derive(Debug, PartialEq, Eq)]
enum Consent {
    Send,
    /// Ask the person at the terminal.
    Ask,
    Refuse,
}

/// The rule of the yes. `yes` is the `--yes` as it was typed, `code` the shown payload's own. The code
/// sends anywhere; a bare `--yes` only at a terminal, where a person typed it.
fn consent(yes: &Option<Option<String>>, code: &str, terminal: bool) -> Consent {
    match yes {
        Some(Some(given)) if given.trim().eq_ignore_ascii_case(code) => Consent::Send,
        Some(None) if terminal => Consent::Send,
        _ if terminal => Consent::Ask,
        _ => Consent::Refuse,
    }
}

/// The text `c3 complain` shows and sends: the argument or the file's content, with the kind in
/// brackets before it. `Err`: why there is none; nothing is cut to fit.
fn complaint_text(args: &ComplainArgs) -> Result<String, String> {
    let given = match (&args.text, &args.file) {
        (Some(text), _) => text.clone(),
        (None, Some(path)) => read_text_file(path)?,
        (None, None) => String::new(),
    };
    let text = given.trim();
    if text.is_empty() {
        return Err("the text is empty; give \"<text>\" or --file <path>".into());
    }
    let text = match args.kind {
        Some(kind) => format!("[{}] {text}", kind.word()),
        None => text.to_string(),
    };
    if crate::pack::redact::redact(&text).1 > 0 {
        return Err(
            "the text holds something that looks like a key or a password; nothing was sent - take it out"
                .into(),
        );
    }
    if text.len() > telemetry::MAX_TEXT {
        return Err(telemetry::too_long(text.len()));
    }
    Ok(text)
}

/// A text file of a complaint. Never more than one byte over the limit is read.
fn read_text_file(path: &std::path::Path) -> Result<String, String> {
    use std::io::Read;
    let why = |e: io::Error| format!("the file {} cannot be read ({e})", path.display());
    let file = std::fs::File::open(path).map_err(why)?;
    let mut bytes = Vec::new();
    file.take(telemetry::MAX_TEXT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(why)?;
    if bytes.len() > telemetry::MAX_TEXT {
        return Err(format!(
            "the file {} holds more than {} bytes; nothing was sent and nothing was cut - shorten it, or send it in parts",
            path.display(),
            telemetry::MAX_TEXT
        ));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("the file {} is not UTF-8 text", path.display()))?;
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

/// Arguments of `c3 forget-me`: ask the intake to erase everything this installation sent (the
/// newest stored complaint reference, or a pending deletion's, proves ownership), and remove the
/// local telemetry files once the intake CONFIRMED it.
#[derive(Args, Debug, Default)]
pub struct ForgetMeArgs {
    /// Delete without the confirmation prompt.
    #[arg(long)]
    pub yes: bool,

    /// The public reference to prove ownership with (default: a pending deletion's, else the
    /// newest one a complaint stored).
    #[arg(long)]
    pub public_ref: Option<String>,

    /// Of the events and complaints, without `--public-ref`: ask the intake first when C3 has a
    /// reference, and remove the local files also when it answers to each that it has no such
    /// complaint; without a reference remove the local files alone. The arena votes are deleted at
    /// the hub all the same, with the key here.
    #[arg(long)]
    pub local: bool,
}

/// Arguments of `c3 telemetry` - one form per call (the plugin's `codex-telemetry.ps1` forms):
/// `--status` (or the `status` subcommand), `--flush`, `--forget [--public-ref <ref>] [--local]
/// [--yes]` and `--backfill-ratings [--dry-run]`.
#[derive(Args, Debug, Default)]
#[command(args_conflicts_with_subcommands = true)]
pub struct TelemetryArgs {
    #[command(subcommand)]
    pub action: Option<TelemetryAction>,

    /// The switch and where it comes from, the intake, the spool, the instance id. Reads only.
    #[arg(long)]
    pub status: bool,

    /// (R24) Send the marks of this repository's tasks that were never sent (findings.json
    /// `ratings` without `telemetry_sent`) as rating events, once.
    #[arg(long)]
    pub backfill_ratings: bool,

    /// With `--backfill-ratings`: print what would be sent (classes only), write nothing.
    #[arg(long)]
    pub dry_run: bool,

    /// With `--backfill-ratings`: where consultations are stored (relative: to the git repo root).
    #[arg(long, default_value = ".collab")]
    pub collab_dir: String,

    /// With `--backfill-ratings` and `--flush`: on | off for this call; empty =
    /// `CODEX_CONSULT_TELEMETRY`.
    #[arg(long, default_value = "")]
    pub telemetry: String,

    /// THE sender, once: deliver the spool (the outbox rule - delivered lines removed, lines
    /// appended meanwhile kept) and write the last flush's record `last-flush.json` {time, result,
    /// delivered, kept, dropped, rejected, http, not_spooled_seen, not_spooled_folded, notes} -
    /// folding the not-spooled files of gone producers into one of its notes (the record saved
    /// BEFORE the files are deleted; not_spooled_folded {name, bytes} names the files a fold
    /// covers; a legacy file is first staged as telemetry-not-spooled-legacy-<utc ticks>.ndjson).
    #[arg(long)]
    pub flush: bool,

    /// Delete my data: with `--public-ref <ref>` at the intake, with `--local` here (both: the
    /// intake FIRST, the local files only after it confirmed).
    #[arg(long)]
    pub forget: bool,

    /// With `--forget`: the public_ref a delivered complaint printed (the intake's proof of
    /// ownership); without it a pending deletion's.
    #[arg(long)]
    pub public_ref: Option<String>,

    /// With `--forget`: remove the local spool, the salt, the references and the counters.
    #[arg(long)]
    pub local: bool,

    /// With `--forget --local` alone: remove without asking.
    #[arg(long)]
    pub yes: bool,
}

/// The `c3 telemetry` actions.
#[derive(Subcommand, Debug)]
pub enum TelemetryAction {
    /// Print the on/off status and the instance id.
    Status,
}

/// `c3 complain "<text>"`: print the exact payload, ask before sending, print the public
/// reference to quote on the forum.
pub fn run_complain(args: ComplainArgs) -> i32 {
    let args = args.sorted();
    let text = match complaint_text(&args) {
        Ok(text) => text,
        Err(why) => {
            eprintln!("c3 complain: {why}");
            return 2;
        }
    };
    let last_run = telemetry::last_run_summary(&args.collab_dir);
    // a yes is typed by a person: an answer from a pipe is none
    let terminal = io::stdin().is_terminal();
    let code = std::cell::RefCell::new(String::new());
    let confirm = |payload: &telemetry::Proposal| -> bool {
        println!("Complaint payload:");
        println!("{}", payload.shown);
        *code.borrow_mut() = payload.code.to_string();
        match consent(&args.yes, payload.code, terminal) {
            Consent::Send => true,
            Consent::Ask => prompt_yes_no("Send? [y/N] "),
            Consent::Refuse => false,
        }
    };
    match telemetry::complain(&text, last_run.as_deref(), confirm) {
        Ok(Some(reference)) => {
            println!("Sent. Public reference: {reference}");
            println!("Quote it on https://xelth.com/F/p/c3 or in a mail.");
            0
        }
        Ok(None) => {
            println!("Not sent.");
            if !terminal {
                let code = code.borrow();
                match &args.yes {
                    Some(None) => println!("Without a terminal a bare --yes is no yes."),
                    Some(Some(_)) => {
                        println!("The code after --yes is not the code of this payload.")
                    }
                    None => {}
                }
                println!("Code of this payload: {code}");
                println!("Show it to the user; after a clear yes the same command with --yes {code} sends exactly this payload:");
                println!("  {}", command_with_code(&args, &code));
            }
            0
        }
        Err(e) => {
            eprintln!("c3 complain: {e}");
            1
        }
    }
}

/// The command that sends the shown payload. A text stands as a placeholder: how it is quoted is the
/// shell's affair, and it stands in the payload above.
fn command_with_code(args: &ComplainArgs, code: &str) -> String {
    let mut command = "c3 suggest".to_string();
    if let Some(kind) = args.kind {
        command.push_str(&format!(" --kind {}", kind.word()));
    }
    command.push_str(&format!(" --yes {code}"));
    // it chooses the last run in the payload, and so the code
    if args.collab_dir != ".collab" {
        command.push_str(&format!(" --collab-dir {}", quoted(&args.collab_dir)));
    }
    match &args.file {
        Some(path) => command.push_str(&format!(" --file {}", quoted(&path.display().to_string()))),
        None => command.push_str(" \"<the same text>\""),
    }
    command
}

/// A path as an argument of the printed command: in double quotes; where the shell would read something
/// inside them (a quote, `$`, a backquote), in single quotes, which the POSIX shells and PowerShell take
/// as they are; with both kinds there is no one form for them all, and the person quotes it.
fn quoted(path: &str) -> String {
    if !path.contains(['"', '$', '`']) {
        format!("\"{path}\"")
    } else if !path.contains('\'') {
        format!("'{path}'")
    } else {
        "<the same path, quoted for your shell>".to_string()
    }
}

/// The request of the two deletions; a typed reference that is no public_ref: that one (F20-11, R41) - a
/// usage error, before anything is read.
fn request(command: Command, typed: Option<&str>, local: bool) -> Result<Request, &str> {
    let typed = typed.map(str::trim);
    match typed.filter(|r| !telemetry::is_public_ref(r)) {
        Some(no_ref) => Err(no_ref),
        None => Ok(Request {
            command,
            typed: typed.map(str::to_string),
            local,
        }),
    }
}

/// `c3 forget-me` (`.collab/votes-b/deletion.md`, section 4): what the user approves of the events and
/// complaints is read first and carried across the deletion of the arena votes (whose key proves them),
/// which comes first and is done whatever the plan is.
pub fn run_forget_me(args: ForgetMeArgs) -> i32 {
    let request = match request(Command::ForgetMe, args.public_ref.as_deref(), args.local) {
        Ok(r) => r,
        Err(typed) => {
            println!("c3 forget-me: '{typed}' is not a public_ref (letters, digits, dot, dash, underscore); nothing was asked, sent or removed.");
            return 1;
        }
    };
    let mut said = Said::aloud();
    let exit = forget_me(request, args.yes, &mut said);
    said.end();
    exit
}

fn forget_me(request: Request, yes: bool, said: &mut Said) -> i32 {
    let (hub, dir) = (telemetry::hub(), telemetry::telemetry_dir());
    let deletion = Deletion::read(&hub, &dir, request);
    let at_once = deletion.at_once(said);
    if at_once.is_some() && !votes::key_here(&votes::home()) {
        said.say(Line::NoKey);
        return 1;
    }
    if !yes {
        println!("{}", deletion.question(true));
        if !prompt_yes_no("Delete now? [y/N] ") {
            said.say(Line::AnsweredNo);
            return at_once.unwrap_or(0);
        }
    }
    let done = votes::forget(&votes::home(), &votes::Tools::real(), said);
    match at_once.unwrap_or_else(|| deletion.act(&telemetry::RealDisk, said)) {
        0 => i32::from(!done),
        exit => exit,
    }
}

/// `c3 telemetry --forget`: the same without the votes.
fn run_forget(args: &TelemetryArgs) -> i32 {
    let request = match request(Command::Forget, args.public_ref.as_deref(), args.local) {
        Ok(r) => r,
        Err(typed) => {
            println!("{TOOL}: -PublicRef '{typed}' is not a public_ref (letters, digits, dot, dash, underscore); nothing was asked or removed.");
            return 1;
        }
    };
    let (hub, dir) = (telemetry::hub(), telemetry::telemetry_dir());
    let deletion = Deletion::read(&hub, &dir, request);
    if deletion.plan == Plan::Nothing {
        println!("{TOOL}: -Forget needs -PublicRef <ref> (delete the data of this instance at the intake), -Local (remove the local spool and the salt), or both.");
        return 1;
    }
    let mut said = Said::aloud();
    let ask = !args.yes && matches!(deletion.plan, Plan::LocalOnly { .. });
    if ask {
        println!("{}", deletion.question(false));
    }
    let exit = if ask && !prompt_yes_no("Remove it? [y/N] ") {
        said.say(Line::AnsweredNo);
        1
    } else {
        deletion.act(&telemetry::RealDisk, &mut said)
    };
    said.end();
    exit
}

impl TelemetryArgs {
    /// (0.2.16, F04) This form inside a child ([`super::ChildGate`]): the status alone is the MCP
    /// server's `c3_telemetry_status`; `--backfill-ratings` (it rewrites the tasks' findings.json and
    /// spools events, its dry run included), `--flush` (sends), `--forget` (asks the intake to
    /// delete, removes local data) and anything else are refused as `codex-telemetry`. The binary
    /// and [`run_telemetry`] both ask it.
    pub fn child_gate(&self) -> super::ChildGate {
        let status = self.status || matches!(self.action, Some(TelemetryAction::Status));
        if status && !self.flush && !self.forget && !self.backfill_ratings {
            super::ChildGate::Mcp("c3_telemetry_status")
        } else {
            super::ChildGate::Refused("codex-telemetry")
        }
    }
}

/// `c3 telemetry`: exactly one form - `--status` / `status` (read-only: it never creates the
/// telemetry salt), `--flush`, `--forget` or `--backfill-ratings [--dry-run]`.
pub fn run_telemetry(args: TelemetryArgs) -> i32 {
    // (0.2.16, F04-1) inside a reviewer or worker child (or a throwaway reviewer worktree) only the
    // status runs: a backfill, a flush or a forget is refused before any lock, write or send
    if let Some(code) = args.child_gate().refuse() {
        return code;
    }
    let status = args.status || matches!(args.action, Some(TelemetryAction::Status));
    let forms = [status, args.flush, args.forget, args.backfill_ratings]
        .iter()
        .filter(|b| **b)
        .count();
    if forms != 1 {
        println!("{TOOL}: give exactly one of -Flush, -Status, -Complain \"<text>\", -Forget, -BackfillRatings (c3 telemetry --status | --flush | --forget | --backfill-ratings; c3 complain \"<text>\").");
        return 1;
    }
    let tele = args.telemetry.trim().to_lowercase();
    if !tele.is_empty() && tele != "on" && tele != "off" {
        println!("{TOOL}: -Telemetry must be on or off (got '{tele}').");
        return 1;
    }
    let override_ = match tele.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    };
    if args.dry_run && !args.backfill_ratings {
        println!("{TOOL}: -DryRun goes with -BackfillRatings.");
        return 1;
    }
    if !args.forget {
        if args.local {
            println!("{TOOL}: -Local goes with -Forget.");
            return 1;
        }
        if args.public_ref.is_some() {
            println!("{TOOL}: -PublicRef goes with -Forget.");
            return 1;
        }
    }
    if args.backfill_ratings {
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let repo_root = crate::providers::resolve_repo_root(&cwd);
        let collab_root = crate::providers::resolve_collab_root(&repo_root, &args.collab_dir);
        return telemetry::backfill::run(&collab_root, &telemetry::switch(override_), args.dry_run);
    }
    if args.flush {
        // TEST HOOK (test mode only): the NAMES of every variable this process inherited (never a
        // value) - (wave 6) a run starts its sender with the allow-listed environment only
        telemetry::sender::dump_env_names_hook();
        let sw = telemetry::switch(override_);
        if !sw.on {
            println!(
                "{TOOL}: telemetry is off ({}): nothing is sent; the spool stays as it is.",
                sw.source
            );
            return 0;
        }
        // the intake URL refused (CODEX_CONSULT_TELEMETRY_URL not https, plain http not to a
        // loopback host in test mode): refused before any connection
        let hub = telemetry::hub();
        if !hub.error.is_empty() {
            println!("{TOOL}: not delivered: {}", hub.error);
            return 1;
        }
        return match telemetry::flush_now() {
            Ok(r) if !r.skipped.is_empty() => {
                // (wave 3d, F24-6) the record's warning is said on a skipped flush too
                println!(
                    "{TOOL}: skipped - {}{}",
                    r.skipped,
                    if r.last_warning.is_empty() {
                        String::new()
                    } else {
                        format!("; warning: {}", r.last_warning)
                    }
                );
                if r.skipped.starts_with("another flush") {
                    2
                } else {
                    1
                }
            }
            Ok(r) => {
                // (wave 5) the plugin's line: `codex-telemetry: <result>` - the same text the last
                // flush's record keeps; exit 1 when the send stopped before everything was sent
                println!(
                    "{TOOL}: {}{}",
                    r.result_text(),
                    if r.last_warning.is_empty() {
                        String::new()
                    } else {
                        format!("; warning: {}", r.last_warning)
                    }
                );
                if r.stopped.is_empty() {
                    0
                } else {
                    1
                }
            }
            Err(e) => {
                println!("{TOOL}: not delivered - {e}");
                1
            }
        };
    }
    if args.forget {
        return run_forget(&args);
    }
    print_status();
    0
}

/// Why a file that is there cannot be read now; `None` for one that can, or that is not there.
fn unread(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    let first = std::fs::File::open(path).and_then(|mut f| f.read(&mut [0u8; 1]));
    match first {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Some(c3_core::one_line(&e.to_string()))
        }
        _ => None,
    }
}

/// `c3 telemetry --status`: the switch and its source, the intake, the spool's counts, the events
/// not spooled since the last flush, a pending deletion, the last flush, the instance id and the
/// notice - in the plugin's `-Status` layout. Reads only (never creates the salt).
fn print_status() {
    let sw = telemetry::switch(None);
    let hub = telemetry::hub();
    let dir = telemetry::telemetry_dir();
    println!(
        "{TOOL}: telemetry {} ({}) - CODEX_CONSULT_TELEMETRY=off switches it off, --telemetry off for one run; README \"Telemetry\"",
        sw.text(),
        sw.source
    );
    // Give and take: the switch that stops the sending stops the collected ratings too.
    if sw.on {
        println!("give & take: on - C3 may use what all installations collect (today the draw of reviewers uses no ratings); with CODEX_CONSULT_TELEMETRY=off it is neither fetched nor used");
    } else {
        println!("give & take: off - {}", telemetry::COLLECTED_OFF);
    }
    println!("read       : {READ_JUST_NOW}");
    if c3_core::test_hooks::mode_on() {
        println!("test mode  : ON - CODEX_CONSULT_TEST_MODE=1: test hooks are honoured and plain http to a loopback intake is accepted");
    }
    if !hub.error.is_empty() {
        println!("intake     : REFUSED - {}", hub.error);
    } else if hub.source == "the default" {
        println!(
            "intake     : {} (the default; CODEX_CONSULT_TELEMETRY_URL overrides)",
            hub.base
        );
    } else {
        println!("intake     : {} ({})", hub.base, hub.source);
    }
    let spool = telemetry::Spool::new(&dir, hub.base.clone());
    let (events, other, bad, oldest) = spool.counts();
    let files = usize::from(dir.join("spool.ndjson").is_file());
    let oldest = oldest
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|d| {
            format!(
                "; oldest queued {}",
                d.with_timezone(&chrono::Local)
                    .format("%Y-%m-%dT%H:%M:%S%:z")
            )
        })
        .unwrap_or_default();
    if let Some(why) = unread(&dir.join("spool.ndjson")) {
        println!(
            "spool      : {} cannot be read now ({why}), so how much it holds is not known",
            dir.join("spool.ndjson").display()
        );
    } else {
        println!(
            "spool      : {} - {events} event(s), {other} complaint(s){} in {files} file(s){oldest}",
            dir.join("spool.ndjson").display(),
            if bad > 0 {
                format!(", {bad} unreadable line(s)")
            } else {
                String::new()
            }
        );
    }
    // (wave 3b, E2) the events not spooled since the last flush, summed over every producer's file
    // and the legacy files
    let paths = telemetry::local_paths(&dir);
    let ns = telemetry::notspooled::count(&paths, false);
    let files_text = if ns.files > 0 {
        format!(
            " ({} line(s) in {} file(s), one per producer - a flush folds those of gone producers into the last flush's record)",
            ns.total, ns.files
        )
    } else {
        String::new()
    };
    if ns.count > 0 {
        println!(
            "not spooled: {} event(s) since the last flush - the latest {}: {}{files_text}",
            ns.count, ns.when, ns.last
        );
    } else {
        println!("not spooled: none since the last flush{files_text}");
    }
    // (wave 3b, E3) a local deletion that runs, or that died halfway: its marker and its owner
    let fm = telemetry::notspooled::forgetting_owner(&paths.marker);
    if fm.there && fm.alive {
        println!("forgetting : {}", fm.why);
    } else if fm.there {
        println!(
            "forgetting : the marker {} is there - its owner {}",
            paths.marker.display(),
            if fm.pid > 0 {
                format!("pid {} is gone", fm.pid)
            } else {
                "is not named".to_string()
            }
        );
    }
    // (wave 5; the plugin's wave 28d D3) the sender lock as its owner record says (read only):
    // busy, stuck (30 minutes), or a record its owner left behind
    if let Some(line) = telemetry::sender_status(&dir) {
        println!("sender     : {line}");
    }
    let slot = telemetry::read_record(&dir);
    if let Some(held) = telemetry::held_words(&dir, &slot) {
        let when = match &slot {
            RecordSlot::Is(r) => format!(", since {}, {} attempt(s)", r.since, r.attempts),
            _ => String::new(),
        };
        println!("forgetting : {held}{when} - no event or complaint is queued or sent while that record is there");
    }
    let read = std::fs::read_to_string(&paths.last);
    let last = read
        .as_ref()
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok());
    let result = last
        .as_ref()
        .and_then(|v| v.get("result"))
        .and_then(|x| x.as_str())
        .unwrap_or("");
    let record = paths.last.display();
    if let Err(e) = &read {
        if e.kind() == io::ErrorKind::NotFound {
            println!("last flush : never");
        } else {
            let why = c3_core::one_line(&e.to_string());
            println!("last flush : its record {record} cannot be read ({why})");
        }
    } else if result.is_empty() {
        println!("last flush : its record {record} holds no result");
    } else {
        println!(
            "last flush : {} - {result}",
            last.as_ref()
                .and_then(|v| v.get("time"))
                .and_then(|x| x.as_str())
                .unwrap_or("?")
        );
    }
    // (wave 3b) what the telemetry client did or saw on its own (the record's notes)
    let notes = last
        .as_ref()
        .and_then(|v| v.get("notes"))
        .and_then(|n| n.as_array())
        .cloned()
        .unwrap_or_default();
    for n in notes
        .iter()
        .filter_map(|n| n.as_str())
        .filter(|n| !n.is_empty())
    {
        println!("note       : {n}");
    }
    match telemetry::instance_id_if_exists() {
        Some(id) => println!(
            "instance id: {id} (SHA-256 of the salt {} and the machine name; a new salt makes a new instance)",
            dir.join("salt").display()
        ),
        None => match telemetry::read_salt(&dir) {
            Salt::Unread(why) => println!(
                "instance id: not known now - the salt {} cannot be read ({why}); no event is made while it cannot",
                dir.join("salt").display()
            ),
            _ => println!("instance id: (none yet - the first event creates the salt)"),
        },
    }
    println!(
        "{}",
        telemetry::votes::status_line(&telemetry::votes::home(), &telemetry::hub().base)
    );
    let notice = telemetry::notice_marker();
    if telemetry::votes_notice_shown() {
        println!("notice     : shown ({})", notice.display());
    } else if std::fs::read_to_string(&notice).is_err() && notice.exists() {
        println!("notice     : {} is there and cannot be read - while it cannot, no notice is shown and no vote is made", notice.display());
    } else if notice.exists() {
        println!("notice     : shown before the arena votes ({}) - the next consultation with telemetry on shows what changed; no vote is made before", notice.display());
    } else {
        println!("notice     : not shown yet - the next consultation with telemetry on prints it; no vote is made before");
    }
}

/// Print a prompt and read a `y`/`yes` answer from stdin; anything else is no.
fn prompt_yes_no(prompt: &str) -> bool {
    print!("{prompt}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().read_line(&mut line).is_err() {
        return false;
    }
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(
        text: Option<&str>,
        file: Option<&std::path::Path>,
        kind: Option<ComplaintKind>,
    ) -> ComplainArgs {
        ComplainArgs {
            text: text.map(str::to_string),
            file: file.map(std::path::Path::to_path_buf),
            kind,
            ..Default::default()
        }
    }

    /// The folder of the consultations chooses the last run in the payload, and with it the code.
    #[test]
    fn the_printed_command_names_a_collab_dir_of_its_own() {
        let mut a = args(Some("x"), None, None);
        a.collab_dir = ".collab".into();
        assert_eq!(
            command_with_code(&a, "0a1b"),
            "c3 suggest --yes 0a1b \"<the same text>\""
        );
        a.collab_dir = "other dir".into();
        assert_eq!(
            command_with_code(&a, "0a1b"),
            "c3 suggest --yes 0a1b --collab-dir \"other dir\" \"<the same text>\""
        );
        assert_eq!(quoted("a \"b\" $c"), "'a \"b\" $c'");
        assert_eq!(
            quoted("it's \"x\""),
            "<the same path, quoted for your shell>"
        );
    }

    /// Without a terminal only the code of the shown payload is a yes; at a terminal a wrong one asks.
    #[test]
    fn only_the_code_is_a_yes_without_a_terminal() {
        let code = "0a1b2c3d4e5f";
        let given = |c: &str| Some(Some(c.to_string()));
        for (yes, away, at_terminal) in [
            (None, Consent::Refuse, Consent::Ask),
            (Some(None), Consent::Refuse, Consent::Send),
            (given("0a1b2c3d4e50"), Consent::Refuse, Consent::Ask),
            (given(""), Consent::Refuse, Consent::Ask),
            (given(code), Consent::Send, Consent::Send),
        ] {
            assert_eq!(consent(&yes, code, false), away, "{yes:?}");
            assert_eq!(consent(&yes, code, true), at_terminal, "{yes:?}");
        }
    }

    /// The kind stands in brackets before the text; a text of the limit goes, one byte more is refused
    /// and nothing is cut. Bytes are counted, not characters.
    #[test]
    fn a_text_is_taken_whole_or_refused() {
        assert_eq!(
            complaint_text(&args(Some(" the panel hung \n"), None, None)).unwrap(),
            "the panel hung"
        );
        assert_eq!(
            complaint_text(&args(Some("a watcher"), None, Some(ComplaintKind::Idea))).unwrap(),
            "[idea] a watcher"
        );
        assert!(complaint_text(&args(Some("  \n"), None, Some(ComplaintKind::Fault))).is_err());

        let full = "x".repeat(telemetry::MAX_TEXT);
        assert_eq!(
            complaint_text(&args(Some(&full), None, None)).unwrap(),
            full
        );
        // what looks like a key is not sent, whatever file it stands in
        let key = format!(
            "it failed with OPENAI_API_KEY=sk-proj-{}",
            "a1B2".repeat(12)
        );
        let why = complaint_text(&args(Some(&key), None, None)).unwrap_err();
        assert!(why.contains("looks like a key"), "{why}");
        // the bracketed word counts
        let why = complaint_text(&args(Some(&full), None, Some(ComplaintKind::Idea))).unwrap_err();
        assert!(
            why.contains("8199 bytes") && why.contains("nothing was cut"),
            "{why}"
        );
        let wide = "\u{44f}".repeat(telemetry::MAX_TEXT / 2 + 1);
        assert!(complaint_text(&args(Some(&wide), None, None)).is_err());
    }

    #[test]
    fn a_file_is_read_whole_or_refused() {
        let dir = std::env::temp_dir().join(format!(
            "c3-complain-file-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("text.md");

        std::fs::write(&file, "\u{feff}first line\nsecond line\n").unwrap();
        assert_eq!(
            complaint_text(&args(None, Some(&file), Some(ComplaintKind::Fault))).unwrap(),
            "[fault] first line\nsecond line"
        );
        std::fs::write(&file, "x".repeat(telemetry::MAX_TEXT + 1)).unwrap();
        let why = complaint_text(&args(None, Some(&file), None)).unwrap_err();
        assert!(why.contains("holds more than 8192 bytes"), "{why}");
        std::fs::write(&file, [0xff, 0xfe, 0x41]).unwrap();
        let why = complaint_text(&args(None, Some(&file), None)).unwrap_err();
        assert!(why.contains("is not UTF-8 text"), "{why}");
        let why = complaint_text(&args(None, Some(&dir.join("none")), None)).unwrap_err();
        assert!(why.contains("cannot be read"), "{why}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! `c3 dashboard`: a read-only page on this machine with the plans, the models, what runs and the
//! health ([`crate::dashboard`]).

use std::path::Path;
use std::process::{Command, Stdio};

use chrono::Utc;
use clap::Args;

use crate::dashboard::{collect::Collector, projects, server};
use crate::providers::{get_consult_clock_peek, resolve_collab_root, resolve_repo_root};

/// Arguments of `c3 dashboard`.
#[derive(Args, Debug)]
pub struct DashboardArgs {
    /// The port on 127.0.0.1 (0 = any free one). Without it: 7833, or the next free one.
    #[arg(long)]
    pub port: Option<u16>,
    /// Open the page in the browser.
    #[arg(long)]
    pub open: bool,
    /// Print the state once and end; needs --json.
    #[arg(long, requires = "json", conflicts_with_all = ["port", "open", "add"])]
    pub once: bool,
    /// With --once: the document the page reads.
    #[arg(long, requires = "once")]
    pub json: bool,
    /// Add a project folder to the list by hand and end. C3 adds a project itself when `consult`,
    /// `work` or `finish` runs there.
    #[arg(long, value_name = "DIR", conflicts_with_all = ["port", "open"])]
    pub add: Option<String>,
}

impl DashboardArgs {
    /// `--once --json` only reads; a server and an entry in the list are not for a child.
    pub fn child_gate(&self) -> super::ChildGate {
        if self.once {
            super::ChildGate::LocalRead
        } else {
            super::ChildGate::Refused("c3 dashboard")
        }
    }
}

pub fn run(args: DashboardArgs) -> i32 {
    if let Some(code) = args.child_gate().refuse() {
        return code;
    }
    match run_inner(&args) {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("c3 dashboard: {why}");
            1
        }
    }
}

fn run_inner(args: &DashboardArgs) -> Result<(), String> {
    if let Some(dir) = &args.add {
        return add(dir);
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let here = resolve_repo_root(&cwd);
    if args.once {
        let now = get_consult_clock_peek()?.with_timezone(&Utc);
        let state = Collector::default().collect(Some(&here), now);
        println!(
            "{}",
            serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    let listener = server::bind(args.port)?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let key = server::new_key();
    let url = format!("http://127.0.0.1:{port}/?k={key}");
    println!("c3 dashboard: {url}\n(read-only, this machine only; the address is the key to it; Ctrl-C ends it)");
    if args.open && !open(&url) {
        eprintln!("c3 dashboard: no browser could be started - open the address yourself");
    }
    server::serve(listener, key, Some(here))
}

fn add(dir: &str) -> Result<(), String> {
    let path = Path::new(dir);
    if !path.is_dir() {
        return Err(format!("no such folder: {dir}"));
    }
    let root = resolve_repo_root(path);
    let list = projects::list_path().ok_or("no codex home (set CODEX_HOME or HOME)")?;
    projects::record_in(&list, &root, &resolve_collab_root(&root, ""), Utc::now())?;
    println!("c3 dashboard: {} is in the list", root.display());
    Ok(())
}

/// Hand the address to the system's own opener; it is a fixed loopback address.
fn open(url: &str) -> bool {
    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    Command::new(program)
        .args(args)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

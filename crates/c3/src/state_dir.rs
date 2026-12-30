//! C3's per-project folder (0.2.5, wave S1): `<repo>/.c3/`, lowercase, at the repository root,
//! git-ignored as a whole. It holds the manifests (`ROADMAP.md`, `CONTEXT.md`, ... and
//! `profiles.json`), `last-report.md` (the report of the last `c3 finish` / `c3 fail`), `scouts/`,
//! the hand-off `snapshots/` and `lastsnapshot/` (written only on demand), and C3's own cache -
//! `anchor`, `snapshot_seq`, `index/`, `explains/` - one per repository.
//!
//! The folder was inherited as `.eck/` from another tool. This module is the ONE place that names
//! both folders ([`STATE_DIR`], [`LEGACY_STATE_DIR`]) and the ignore files ([`IGNORE_FILE`], with
//! [`LEGACY_IGNORE_FILE`] as the fallback), and it holds the operations on the folder:
//!
//! * [`ensure`] - called by every command that WRITES into the folder: it moves an existing `.eck/`
//!   once ([`migrate_legacy`]), finishes a move an S1 build left half done, moves a legacy cache
//!   `<collab root>/.c3/` entry by entry ([`migrate_collab_cache`]), creates `.c3/`, writes each
//!   missing stub manifest and adds `.c3/` to `.gitignore` when no line ignores it. Inside a C3 child
//!   (`C3_CHILD`) it creates and moves nothing: a folder that is not there is a refusal.
//! * [`read_path`] - what the read-only commands read: `.c3/`, else `.eck/` until a writing command
//!   moved it.
//! * [`collab_dir`] / [`collab_dir_moving`] - (point 11) a collab directory kept inside the folder
//!   (`.eck/collab`) follows the move; every collab path a command resolves goes through one of them.
//!   (S2, F36-4) Only [`collab_dir_moving`] may move the folder, and only a real consultation or work
//!   start calls it; [`collab_dir`], the default, never moves anything.
//! * [`prepare_dir`] / [`write_in`] - (S2, F36-1/F36-3) where a writer puts a file: always the
//!   folder as it is NOW (a path in `.eck/` that the move carried to `.c3/` is taken there), never
//!   through a link, and a legacy folder that is gone is never created again.
//! * [`begin_run`] - (S2, F36-6) a consultation or work run that starts with its records under the
//!   legacy folder creates them under the move lock, so it cannot begin between the live-run check
//!   and the rename; (0.2.5, F57-6) inside the folder its task directory and `handoffs/` (`work/`)
//!   are made through handles and a link there refuses the run ([`run_dirs`]).
//! * [`state_folder`] - (0.2.5, acceptance answer 2) the one function that creates `.c3/`: beside a
//!   real `.eck/` only under the move lock, after the state was read again under it, whatever the
//!   migration switch says - so no writer makes a `.c3/` while `.eck/` is being moved.
//!
//! (S2) The move is taken under an exclusive lock every c3 process of the repository sees
//! ([`MoveLock`]: a file created with exclusive create in the repository's git directory, holding
//! the owner's pid and start time); the state is read again under the lock, the live-run check
//! ([`live_run_under`], fail closed) is repeated there, the old tool's leftovers are relocated
//! INSIDE `.eck/` first and the rename is the last step - so a `.c3/` never holds the old tool's
//! `anchor` at its top. A process that cannot take the lock, and any rename error, reads the state
//! again before it concludes anything. The move never runs through a link (a `.eck` that is a
//! symlink, a junction or another reparse point is left alone; a `.c3` that is one is refused by
//! every writing command), never over an existing path (`.c3` in any form stops it), never while a
//! run may be live under `.eck/`, and when it cannot be made now the command goes on with the
//! legacy folder for that run and says so. It is off with `C3_STATE_MIGRATE=off` or
//! `"state_migrate": false` in the C3 config (then `.eck/` stays and C3 creates and uses `.c3/` for
//! its own files - created under the move lock like every `.c3/` beside a real `.eck/`, so a
//! process with the switch off never splits a move another process makes; a collab directory
//! placed under `.eck/` is used as given). The SessionStart hook never moves anything
//! ([`forbid_moves`]).
//!
//! (0.2.5 R7b, F47-2) What these operations read, write and move INSIDE the repository goes
//! through directory handles ([`crate::contain`]), from the repository root opened once as an
//! anchor: `.c3/` is created and its stubs written relative to its own handle (opened without
//! following it), a writer's directory is reached one component at a time without following any
//! and its file published by a temporary file and a rename relative to that handle
//! ([`write_in`]), the old tool's leftovers are renamed between handles of `.eck/` and its
//! `legacy/`, the cache entries between handles of the two folders, and `.eck` is renamed to `.c3`
//! relative to the repository root's handle - so a directory swapped for a link after its check
//! can no longer redirect any of them outside. What stays path-based, and why: the move lock (in
//! git's directory, outside the repository's tree, created exclusively), the read-only checks that
//! decide WHETHER to act (the layout, [`link_problem`], the collab resolvers; each act is checked
//! again on the handles), the live-run walk (a read-only, fail-closed look through other modules'
//! record readers), `.gitignore` (a file the user owns at the repository root), and the files
//! callers write by path into a directory [`prepare_dir`] made ready (scouts, explains, the index
//! store, the copy into `lastsnapshot/`).

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use c3_core::run_fs::{self, Held};
use cap_std::fs::Dir;

use crate::contain::{self, Kind, Root, RootError, Step};
use crate::setup::init::{ensure_gitignore_line, stub_content, STUB_MANIFESTS};
use crate::setup::repo_models::{is_link, link_words, step_link_words};

/// The folder's name, at the repository root.
pub const STATE_DIR: &str = ".c3";
/// The name the folder had before (another tool's), read as a fallback and moved once.
pub const LEGACY_STATE_DIR: &str = ".eck";
/// The project's "never put in AI context" list (gitignore syntax, one per directory).
pub const IGNORE_FILE: &str = ".c3ignore";
/// The list's old name, read in a directory that has no [`IGNORE_FILE`].
pub const LEGACY_IGNORE_FILE: &str = ".eckignore";
/// The `.gitignore` line [`ensure`] adds.
pub const GITIGNORE_LINE: &str = ".c3/";
/// The report of the last `c3 finish` / `c3 fail`, directly in the folder.
pub const LAST_REPORT: &str = "last-report.md";
/// Where the old tool's leftovers go inside the folder.
pub const LEGACY_SUBDIR: &str = "legacy";
/// The switch that keeps C3 from moving `.eck/` (`off`).
pub const MIGRATE_ENV: &str = "C3_STATE_MIGRATE";

/// The old tool's files at the top of its folder that C3 never reads: moved into
/// [`LEGACY_SUBDIR`] (`anchor` in particular must not be taken for C3's own anchor).
const LEGACY_LEFTOVERS: &[&str] = &["anchor", "update_seq", "telemetry_queue.json"];
/// The old tool's report, relative to the folder.
const LEGACY_REPORT: [&str; 2] = ["lastsnapshot", "AnswerToSA.md"];
/// The directories of the folder where no task directory lives (the live-run walk does not look
/// into them, and a link there hides no run).
const NOT_RUN_PLACES: &[&str] = &[
    "snapshots",
    "lastsnapshot",
    "scouts",
    "index",
    "explains",
    "legacy",
];

/// How a refusal inside a C3 child reads.
pub const CHILD_REFUSAL: &str = "C3 does not create or move its .c3/ folder inside a C3 child (C3_CHILD is set, or the working directory is inside a throwaway reviewer worktree) - run the command outside the reviewer or worker";

/// The test hook that makes the folder's rename fail (honoured only in test mode), so a failed
/// move can be tested without holding a file open.
pub const RENAME_FAIL_HOOK: &str = "CODEX_CONSULT_TEST_STATE_RENAME_FAIL";
/// (S2) The test hook that holds a mover inside the move (test mode only): with the lock taken and
/// the checks passed, it creates `<value>.held` and waits (at most 60 s) until `<value>` exists.
pub const MOVE_HOLD_HOOK: &str = "CODEX_CONSULT_TEST_STATE_MOVE_HOLD";
/// (S2) The test hook that ends the process between the leftover steps and the rename (test mode
/// only; exit code 86), as a kill there would.
pub const MOVE_KILL_HOOK: &str = "CODEX_CONSULT_TEST_STATE_MOVE_KILL";
/// (S2) The test hook that sets how long a process waits for the move lock, in milliseconds.
pub const LOCK_WAIT_HOOK: &str = "CODEX_CONSULT_TEST_STATE_LOCK_WAIT_MS";
/// (S2) The test hook that makes the listing of a directory of that name fail in the live-run walk
/// (test mode only), as an unreadable run directory would.
pub const UNREADABLE_HOOK: &str = "CODEX_CONSULT_TEST_STATE_UNREADABLE";
/// (0.2.5, acceptance F57-4) The test hook that holds a creator of the move lock right after its
/// exclusive create, inside the gate (test mode only): it creates `<value>.held` and waits (at most
/// 60 s) until `<value>` exists.
pub const LOCK_CREATE_HOLD_HOOK: &str = "CODEX_CONSULT_TEST_STATE_LOCK_CREATE_HOLD";
/// (0.2.5, acceptance F57-4) The test hook that sets the garbage interval of the move lock
/// ([`LOCK_GARBAGE_SECS`]) in seconds (test mode only).
pub const LOCK_GARBAGE_HOOK: &str = "CODEX_CONSULT_TEST_STATE_LOCK_GARBAGE_SECS";

/// How long a process waits for the move lock before it reads the state again.
const LOCK_WAIT_DEFAULT_MS: u64 = 10_000;
/// A move lock older than this is taken over when its owner cannot be shown alive (another host's):
/// a move takes moments. (R7b, F48-2) A live owner's lock is never taken over by age.
const LOCK_STALE_SECS: u64 = 600;
/// A lock file that does not parse is taken over once it is this old (its creator died between
/// the exclusive create and the write - (F57-4) a live creator holds the gate through that interval,
/// so its file is never judged by this rule while it writes).
const LOCK_GARBAGE_SECS: u64 = 10;

/// The garbage interval: [`LOCK_GARBAGE_SECS`], or the test hook [`LOCK_GARBAGE_HOOK`].
fn lock_garbage_secs() -> u64 {
    c3_core::test_hooks::hook(LOCK_GARBAGE_HOOK)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(LOCK_GARBAGE_SECS)
}

/// `<repo>/.c3`.
pub fn path(repo_root: &Path) -> PathBuf {
    repo_root.join(STATE_DIR)
}

/// `<repo>/.eck`.
pub fn legacy_path(repo_root: &Path) -> PathBuf {
    repo_root.join(LEGACY_STATE_DIR)
}

/// A directory that is itself there - not a link to one, read without following it.
fn real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !is_link(&m))
}

/// The folder a read-only command reads: `.c3` when it is a real directory, else (when there is no
/// `.c3` in any form) `.eck` when that is a directory (until a writing command moved it), else
/// `None`. (S2, F36-3) A `.c3` that is a link is never read through; (R7b, F48-1) nor is a `.eck`
/// that is one (read without following it).
pub fn read_path(repo_root: &Path) -> Option<PathBuf> {
    let c3 = path(repo_root);
    match std::fs::symlink_metadata(&c3) {
        Ok(m) if m.is_dir() && !is_link(&m) => return Some(c3),
        Ok(_) => return None,
        Err(_) => {}
    }
    let eck = legacy_path(repo_root);
    real_dir(&eck).then_some(eck)
}

/// (R7b, F48-1/F48-4) Why the path `p` may not be used: it reaches into C3's folder through a link,
/// because `.c3` or `.eck` itself is a link (a symlink, a junction or another reparse point) and `p` lies
/// in it (by name, or - after a resolution that followed the link - in its target), or a component
/// of `p` in the repository is a link that resolves to the folder or into it (an alias). `None`
/// when no link leads into the folder. Every writer that reaches into the folder by a path refuses
/// on it ([`begin_run`]: consultations, panels, work runs); one line, nothing created.
pub fn folder_link_problem(repo_root: &Path, p: &Path) -> Option<String> {
    let abs = lexical(&if p.is_absolute() {
        p.to_path_buf()
    } else {
        repo_root.join(p)
    });
    for name in [STATE_DIR, LEGACY_STATE_DIR] {
        let folder = repo_root.join(name);
        let Ok(m) = std::fs::symlink_metadata(&folder) else {
            continue;
        };
        if !is_link(&m) {
            continue;
        }
        // (`lexical` already took the Windows spelling of each name)
        let by_name = c3_core::paths::repo_relative(&lexical(repo_root), &abs)
            .is_some_and(|r| r.split('/').next().is_some_and(|f| names_equal(f, name)));
        let by_target = match (std::fs::canonicalize(&folder), canonical_prefix(&abs)) {
            (Ok(t), Some(c)) => c.starts_with(crate::providers::dunce_simplify(t)),
            _ => false,
        };
        if by_name || by_target {
            return Some(format!(
                "{name} is {} - C3 never reads or writes through a link, so nothing under it is used (its target is untouched); make {name} a real directory or remove it",
                link_words(&folder)
            ));
        }
    }
    // an alias: a link in the repository that resolves to the folder or into it
    let rel = c3_core::paths::repo_relative(&lexical(repo_root), &abs)?;
    let folders: Vec<PathBuf> = [STATE_DIR, LEGACY_STATE_DIR]
        .iter()
        .filter_map(|n| std::fs::canonicalize(repo_root.join(n)).ok())
        .map(crate::providers::dunce_simplify)
        .collect();
    let mut cur = repo_root.to_path_buf();
    for part in rel.split('/').filter(|s| !s.is_empty()) {
        cur.push(part);
        let Ok(m) = std::fs::symlink_metadata(&cur) else {
            break;
        };
        if !is_link(&m) {
            continue;
        }
        let into = std::fs::canonicalize(&cur)
            .map(crate::providers::dunce_simplify)
            .is_ok_and(|t| folders.iter().any(|f| t.starts_with(f)));
        if into {
            return Some(format!(
                "{} is {} into C3's project folder - C3 never reads or writes through a link, so nothing under it is used",
                shown(repo_root, &cur),
                link_words(&cur)
            ));
        }
    }
    None
}

/// The repo-relative POSIX label of `name` inside the folder `dir` (`.c3/ROADMAP.md`).
pub fn label(dir: &Path, name: &str) -> String {
    let d = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| STATE_DIR.to_string());
    format!("{d}/{name}")
}

/// Whether two path components name the same entry, compared the way the file system compares
/// names: case-insensitively on Windows and macOS, exactly elsewhere.
pub fn names_equal(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// Whether a path component is C3's folder or its legacy name - every exclusion that hides the
/// tool's own folder (reviewer packs, snapshots, `--diff` patches) covers both.
pub fn is_state_component(component: &str) -> bool {
    names_equal(component, STATE_DIR) || names_equal(component, LEGACY_STATE_DIR)
}

/// Which of the two folders a repository has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Layout {
    /// Neither: `c3 init` (or any writing command) creates `.c3/`.
    #[default]
    Absent,
    /// `.c3/` only.
    Current,
    /// `.eck/` only: read as the fallback until a writing command moves it.
    LegacyOnly,
    /// Both: C3 uses `.c3/`; nothing is moved or merged.
    Both,
}

/// The repository's [`Layout`]: `.c3` counts in any form, `.eck` when it is a directory.
pub fn layout(repo_root: &Path) -> Layout {
    let c3 = std::fs::symlink_metadata(path(repo_root)).is_ok();
    let eck = legacy_path(repo_root).is_dir();
    match (c3, eck) {
        (false, false) => Layout::Absent,
        (true, false) => Layout::Current,
        (false, true) => Layout::LegacyOnly,
        (true, true) => Layout::Both,
    }
}

/// (S2, F36-3) Why `<repo>/.c3` cannot be C3's folder: it is a link (a symlink, a junction or
/// another reparse point) or not a directory. `None` when it is a real directory or absent. Every
/// writing command refuses on it (nothing written, nothing created beside it); `c3 doctor` reports
/// it.
pub fn link_problem(repo_root: &Path) -> Option<String> {
    let c3 = path(repo_root);
    let m = std::fs::symlink_metadata(&c3).ok()?;
    if is_link(&m) {
        return Some(format!(
            "{STATE_DIR} is {} - C3 never writes through a link, so every writing command refuses until {STATE_DIR} is a real directory (its target is untouched)",
            link_words(&c3)
        ));
    }
    if !m.is_dir() {
        return Some(format!(
            "{STATE_DIR} exists in the repository root and is not a directory - C3 keeps its project folder there; move it away"
        ));
    }
    None
}

/// Whether C3 may move `.eck/` (default ON): `C3_STATE_MIGRATE=off` (the environment wins) or
/// `"state_migrate": false` in the C3 config keeps it where it is - then C3 creates and uses `.c3/`
/// for its own files.
pub fn migration_enabled() -> bool {
    if let Ok(v) = std::env::var(MIGRATE_ENV) {
        return !v.trim().eq_ignore_ascii_case("off");
    }
    match crate::c3config::load() {
        Ok(Some(cfg)) => cfg.state_migrate,
        _ => true,
    }
}

/// What [`ensure`] did.
#[derive(Debug, Clone, Default)]
pub struct Ensured {
    /// The folder the command writes into: `<repo>/.c3` - or `<repo>/.eck` for this run when its
    /// move had to wait ([`Ensured::deferred`]). A writer goes through [`prepare_dir`] /
    /// [`write_in`], which take a legacy path to `.c3/` once the folder has moved.
    pub dir: PathBuf,
    /// One line per move ([`migrate_legacy`], [`migrate_collab_cache`]).
    pub moved: Vec<String>,
    /// The stub manifests written (repo-relative, `.c3/ROADMAP.md`).
    pub created: Vec<String>,
    /// The folder did not exist before this call.
    pub new_folder: bool,
    /// The `.c3/` line was added to `.gitignore`.
    pub gitignore_added: bool,
    /// (S1 point 11) Why the move of `.eck/` could not be made now (a run may be live under it, the
    /// move lock is held, the rename failed): the command goes on with the legacy folder, nothing
    /// else was created.
    pub deferred: Option<String>,
}

impl Ensured {
    /// The lines a command prints about the folder: the moves, the folder or stubs created, the
    /// `.gitignore` line added. Empty when nothing happened.
    pub fn notes(&self) -> Vec<String> {
        let mut v = self.moved.clone();
        if self.new_folder {
            v.push(format!(
                "created {STATE_DIR}/ (C3's project folder) with {} stub manifest(s) - `c3 doctor` lists the [STUB] markers to resolve",
                self.created.len()
            ));
        } else if !self.created.is_empty() {
            v.push(format!(
                "wrote {} missing stub manifest(s): {}",
                self.created.len(),
                self.created.join(", ")
            ));
        }
        let line = format!("added `{GITIGNORE_LINE}` to .gitignore");
        // the move says it itself
        if self.gitignore_added && !v.iter().any(|l| l.starts_with(&line)) {
            v.push(line);
        }
        v
    }
}

/// Print `notes` for command `cmd`: on stdout in a text run, on stderr when stdout carries JSON.
pub fn print_notes(cmd: &str, notes: &[String], json: bool) {
    for n in notes {
        if json {
            eprintln!("{cmd}: {n}");
        } else {
            println!("{cmd}: {n}");
        }
    }
}

/// Make sure `<repo>/.c3/` exists for a command that writes into it: move an existing `.eck/` once
/// ([`migrate_legacy`]), create the folder, finish a move an S1 build left half done, move a legacy
/// cache `<collab_root>/.c3/` into it ([`migrate_collab_cache`], when the command knows its collab
/// root), write each missing stub manifest and add `.c3/` to `.gitignore` when no line ignores it.
/// (S2, F36-3) A `.c3` that is a link or not a directory is a refusal before anything is done.
/// Inside a C3 child nothing is created or moved: an existing folder is used as it is, a missing one
/// is a refusal ([`CHILD_REFUSAL`]). (S1 point 11) When the move cannot be made now nothing is
/// created: [`Ensured::dir`] is `.eck` for this run and [`Ensured::deferred`] says why - the caller
/// writes through [`write_in`] / [`prepare_dir`], never into `.c3/` blindly.
pub fn ensure(repo_root: &Path, collab_root: Option<&Path>) -> Result<Ensured, String> {
    let dir = path(repo_root);
    if let Some(why) = link_problem(repo_root) {
        return Err(why);
    }
    if crate::engines::child_or_reviewer_worktree().is_some() {
        return if real_dir(&dir) {
            Ok(Ensured {
                dir,
                ..Ensured::default()
            })
        } else {
            Err(CHILD_REFUSAL.to_string())
        };
    }
    let mut out = Ensured {
        dir: dir.clone(),
        ..Ensured::default()
    };
    let m = migrate_legacy(repo_root);
    out.moved = m.notes;
    // set before anything below can end this call, so whoever commits knows whose file it is
    out.gitignore_added = m.gitignore_added;
    if let Some(why) = m.deferred {
        out.moved.push(format!(
            "the project folder could not be moved now ({why}); using {LEGACY_STATE_DIR}/ for this run"
        ));
        out.dir = legacy_path(repo_root);
        out.deferred = Some(why);
        return Ok(out);
    }
    // a `.c3` that appeared meanwhile is held to the same rule
    if let Some(why) = link_problem(repo_root) {
        return Err(why);
    }
    // a collab root inside the legacy folder moved with it
    let collab_root = collab_root.map(|c| moved_with_folder(repo_root, c));
    let collab_root = collab_root.as_deref();
    // (R7b, F47-2) `.c3/` is created relative to the repository root's handle and opened without
    // following it (a link or a non-directory refuses); the stubs are created relative to its handle
    let root = Root::open_anchor(repo_root).map_err(|e| {
        format!(
            "could not create {STATE_DIR}/ (the repository root {})",
            e.words()
        )
    })?;
    // (0.2.5, acceptance answer 2) beside a real `.eck/` only under the move lock ([`state_folder`]):
    // the lock held by another process (a mover, with this process's switch off) means "not now" -
    // the command goes on in `.eck/` for this run and says so; nothing else is created
    let folder = match state_folder(repo_root, &root) {
        Ok((d, fresh)) => {
            out.new_folder = fresh;
            d
        }
        Err(FolderError::Held(why)) => {
            out.moved.push(format!(
                "{STATE_DIR}/ could not be created now ({why}); using {LEGACY_STATE_DIR}/ for this run"
            ));
            out.dir = legacy_path(repo_root);
            out.deferred = Some(why);
            return Ok(out);
        }
        Err(FolderError::Child) => return Err(CHILD_REFUSAL.to_string()),
        Err(FolderError::Step(Step::Create(e))) => {
            return Err(format!("could not create {STATE_DIR}/ ({e})"))
        }
        Err(FolderError::Step(_)) => {
            return Err(link_problem(repo_root)
                .unwrap_or_else(|| format!("{STATE_DIR} is not a real directory")))
        }
    };
    out.moved.extend(finish_half_done(repo_root));
    if let Some(c) = collab_root {
        out.moved.extend(migrate_collab_cache(repo_root, c));
    }
    for name in STUB_MANIFESTS {
        let file = format!("{name}.md");
        if contain::entry(&folder, OsStr::new(&file))
            .ok()
            .flatten()
            .is_some()
        {
            continue;
        }
        // created only when absent - an exclusive create relative to `.c3/`'s handle: never
        // through a link, never over a file that appeared
        let mut create = cap_std::fs::OpenOptions::new();
        create.write(true).create_new(true);
        match folder.open_with(&file, &create) {
            Ok(mut f) => {
                use std::io::Write as _;
                f.write_all(stub_content(name).as_bytes())
                    .map_err(|e| format!("write {STATE_DIR}/{file}: {e}"))?;
                out.created.push(format!("{STATE_DIR}/{file}"));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("write {STATE_DIR}/{file}: {e}")),
        }
    }
    if ensure_gitignore(repo_root)? {
        out.gitignore_added = true;
    }
    Ok(out)
}

/// (R7b, F48-3) The file that marks `.c3/` as finished: written LAST (an exclusive create through
/// the folder's handle) by a fresh creation, by the move once `.eck` is renamed, and by the finish of
/// an unfinished folder. A `.c3/` without it is unfinished: the next writing command relocates the
/// old tool's leftovers at its top - a lone `anchor` included - into `legacy/` before it writes the
/// marker ([`ensure`]), and no snapshot anchor is read from it.
pub const LAYOUT_MARKER: &str = "layout";
/// What the marker holds (the layout version).
const LAYOUT_BODY: &str = "c3 project folder, layout 1\n";

/// (R7b, F48-3) Whether the folder `dir` carries [`LAYOUT_MARKER`] (a regular file, read without
/// following it): only then is an `anchor` at its top C3's own.
pub fn is_finished(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(LAYOUT_MARKER)).is_ok_and(|m| m.is_file() && !is_link(&m))
}

/// Write [`LAYOUT_MARKER`] into the folder's handle (an exclusive create; one already there is
/// kept).
fn write_marker(folder: &Dir) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut o = cap_std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    match folder.open_with(LAYOUT_MARKER, &o) {
        Ok(mut f) => f.write_all(LAYOUT_BODY.as_bytes()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

/// (R7b, F47-2) `.c3` opened relative to the repository root's handle WITHOUT following it (a link
/// or a non-directory refuses). Never created here: [`state_folder`] is the one place that creates
/// it.
fn open_state_folder(root: &Root) -> Result<Dir, Step> {
    contain::open_child(root.dir(), OsStr::new(STATE_DIR), false)
}

/// Why [`state_folder`] gave no handle on `.c3/`.
#[derive(Debug)]
enum FolderError {
    /// `.c3` itself: a link, not a directory, or it could not be created or read.
    Step(Step),
    /// (0.2.5, acceptance answer 2) `.eck/` is a real directory and the move lock could not be taken
    /// (why): `.c3/` was not created now.
    Held(String),
    /// Inside a C3 child `.c3/` is never created ([`CHILD_REFUSAL`]).
    Child,
}

/// (R7b, F47-2/F48-3; 0.2.5, acceptance answer 2) The ONE function that creates `.c3/`: every writer
/// reaches the folder through it ([`ensure`], [`prepare_dir`] / [`write_in`], [`begin_run`] /
/// [`run_dirs`], [`migrate_collab_cache`]); the move ([`migrate_legacy`]) makes `.c3` only by its
/// rename, under the move lock. `.c3` is opened relative to the repository root's handle WITHOUT
/// following it (a link or a non-directory refuses). When it is not there it is created by this
/// rule: while `.eck/` is a real directory a fresh `.c3/` is created only under the [`MoveLock`],
/// with the state read again under it (a mover that renamed `.eck` meanwhile left a `.c3/`, which is
/// then opened, not made) - whatever the migration switch says. A mover holds that lock from its
/// re-read through its rename, so no `.c3/` can appear between them; before this, a writer with the
/// switch off created `.c3/` while another process moved `.eck/`, the rename failed on the non-empty
/// folder and the project had two folders. The lock held by another process is
/// [`FolderError::Held`] ("not now": [`ensure`] goes on in `.eck/` for that run and says so, a run
/// start refuses). When `.eck` is not a real directory (absent, or a link C3 never moves) there is
/// nothing to split and no lock is taken. Inside a C3 child nothing is created. A folder this call
/// created is fresh: it gets [`LAYOUT_MARKER`] at once, before the lock goes. Returns the handle and
/// whether it was fresh. Never called with the move lock held (it would wait for itself).
fn state_folder(repo_root: &Path, root: &Root) -> Result<(Dir, bool), FolderError> {
    match contain::entry(root.dir(), OsStr::new(STATE_DIR)) {
        Ok(Some(_)) => {
            return open_state_folder(root)
                .map(|d| (d, false))
                .map_err(FolderError::Step)
        }
        Ok(None) => {}
        Err(e) => return Err(FolderError::Step(Step::Io(e))),
    }
    if crate::engines::child_or_reviewer_worktree().is_some() {
        return Err(FolderError::Child);
    }
    // `.eck` a real directory - or one that cannot be read (fail closed): only under the lock
    let _lock = match contain::entry(root.dir(), OsStr::new(LEGACY_STATE_DIR)) {
        Ok(Some(Kind::Dir)) | Err(_) => Some(
            MoveLock::acquire(repo_root, "create the project folder").map_err(FolderError::Held)?,
        ),
        Ok(_) => None,
    };
    // the state again (under the lock when there is one): the create says whether `.c3` is there now
    let fresh = match root.dir().create_dir(STATE_DIR) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false,
        Err(e) => return Err(FolderError::Step(Step::Create(e))),
    };
    let d = open_state_folder(root).map_err(FolderError::Step)?;
    if fresh {
        let _ = write_marker(&d);
    }
    Ok((d, fresh))
}

/// The moves of `c3 doctor --fix`: [`migrate_legacy`], the finish of a half-done move and
/// [`migrate_collab_cache`], without the stubs (`c3 doctor` reports, it does not provision). The
/// caller keeps it out of a C3 child. `Err("not moved: <why>")` when the move of `.eck/` had to wait
/// (a run may be live under it, the lock is held, the rename failed); `.eck/` was not renamed then.
pub fn migrate(repo_root: &Path, collab_root: &Path) -> Result<Vec<String>, String> {
    let m = migrate_legacy(repo_root);
    if let Some(why) = m.deferred {
        return Err(format!("not moved: {why}"));
    }
    let mut v = m.notes;
    v.extend(finish_half_done(repo_root));
    v.extend(migrate_collab_cache(
        repo_root,
        &moved_with_folder(repo_root, collab_root),
    ));
    Ok(v)
}

/// A path inside `<repo>/.eck/` that the folder's move has carried to `<repo>/.c3/`: the same
/// relative path under `.c3/` when `.eck` is gone and `.c3` is a real directory; otherwise the path
/// as given. Never moves anything.
pub fn moved_with_folder(repo_root: &Path, p: &Path) -> PathBuf {
    match split_state_path(repo_root, p) {
        Some((StateName::Legacy, rest))
            if std::fs::symlink_metadata(legacy_path(repo_root)).is_err()
                && real_dir(&path(repo_root)) =>
        {
            join_rest(&path(repo_root), &rest)
        }
        _ => p.to_path_buf(),
    }
}

/// Add [`GITIGNORE_LINE`] to the repository's root `.gitignore` when no line of it ignores
/// `.c3/` (a `.c3`, `/.c3/`, `.*` ... line counts; a later negation is honoured). Returns whether
/// the line was added.
pub fn ensure_gitignore(repo_root: &Path) -> Result<bool, String> {
    let gi_path = repo_root.join(".gitignore");
    let existing = match std::fs::read_to_string(&gi_path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("read .gitignore: {e}")),
    };
    if gitignore_ignores_state_dir(repo_root, &existing) {
        return Ok(false);
    }
    match ensure_gitignore_line(&existing, GITIGNORE_LINE) {
        Some(updated) => {
            std::fs::write(&gi_path, updated).map_err(|e| format!("write .gitignore: {e}"))?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Whether a root `.gitignore` body ignores the directory `.c3` at the repository root.
pub fn gitignore_ignores_state_dir(repo_root: &Path, body: &str) -> bool {
    let mut b = ignore::gitignore::GitignoreBuilder::new(repo_root);
    for line in body.lines() {
        let _ = b.add_line(None, line);
    }
    match b.build() {
        Ok(g) => g.matched(path(repo_root), true).is_ignore(),
        Err(_) => false,
    }
}

// ------------------------------------------------------------------------------ the move lock

/// What a move lock file holds (diagnostics and the stale rule).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct LockRec {
    pid: u32,
    start_time: String,
    host: String,
    created: String,
    purpose: String,
    token: String,
}

/// (S2, F36-1) The exclusive lock of the folder's move, seen by every c3 process of the repository:
/// a file created with exclusive create in the repository's git directory (git's common dir, so
/// every worktree of the repository finds it there; its name carries a hash of the worktree root),
/// or - outside a git repository - in the temp directory; never inside `.eck/` or `.c3/`. It holds
/// the owner's pid and start time and is stale when that owner is gone (the liveness rule of the
/// recovery records), or - an owner that cannot be shown alive - when it is older than
/// [`LOCK_STALE_SECS`] (never while its owner lives, R7b). Released (the file removed) on
/// drop. (F57-4) Its creation, its takeover and its release each happen under the
/// [`takeover_gate`]. The mover holds it from the re-read of the state through the rename; a run
/// that starts under the legacy folder holds it while it creates its records ([`begin_run`]); a
/// writer holds it while it creates a fresh `.c3/` beside a real `.eck/` ([`state_folder`]).
#[derive(Debug)]
pub struct MoveLock {
    path: PathBuf,
    token: String,
}

impl Drop for MoveLock {
    fn drop(&mut self) {
        // under the gate, so a takeover of this very record cannot fall between the compare and
        // the removal (without the gate the release still happens, as before)
        let _gate = takeover_gate(&self.path);
        if read_lock(&self.path).is_some_and(|r| r.token == self.token) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// The name of the gate file of the move lock at `lock`: `<lock>.gate`, next to it.
fn gate_path(lock: &Path) -> PathBuf {
    let mut name = lock.as_os_str().to_os_string();
    name.push(".gate");
    PathBuf::from(name)
}

/// (0.2.5, found by the acceptance review; F57-4) The gate of the move lock: an OS lock on the file
/// `<lock>.gate`, held for each step that changes who owns the lock - the CREATION (from before the
/// exclusive create through the complete, flushed record and its read-back, or the removal of a
/// file whose write failed: [`try_create_lock`]), the TAKEOVER's compare-and-remove
/// ([`take_over_if_stale`]) and the owner's RELEASE (drop). The takeover read the record, judged it
/// stale, read it again and removed the file - two separate steps: of two processes that judged the
/// same stale record, the first could remove it and create its own lock between the second's
/// compare and its removal, the second then removed THAT lock and created another, and both held
/// "the" lock - two movers in the section the lock exists to keep single. Under the gate the compare
/// and the removal are one step among C3 processes. (F57-4) The creation was outside it: a creator
/// suspended between its exclusive create and its write for longer than [`LOCK_GARBAGE_SECS`] had
/// its still-empty file taken over as garbage, and when it resumed its write into the unlinked
/// file succeeded (Unix) and it returned as a second owner. Now a creator's empty file exists only
/// while its creator holds the gate, a taker cannot remove it meanwhile, and the creator returns
/// success only after reading its own record back under the gate. The OS releases the lock when
/// its holder dies, so the gate has no stale state of its own (an empty file a creator left by
/// dying inside the gate is garbage after the interval, as before), and the gate file is never
/// removed (removing a locked file would bring the same race back). What it cannot do: it is an
/// OS lock, so it binds the C3 processes of one machine (and of hosts whose shared file system has
/// working OS locks); a process of ANOTHER host on a file system without working OS locks is held
/// only by the age rules ([`LOCK_STALE_SECS`], [`LOCK_GARBAGE_SECS`]) - the read-back still keeps a
/// creator whose file was replaced from returning as an owner - and a c3 older than 0.2.5 takes no
/// gate at all. `None` when the gate cannot be opened or is not free within a second: a taker then
/// removes nothing, a creator creates nothing.
fn takeover_gate(lock: &Path) -> Option<std::fs::File> {
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(gate_path(lock))
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match f.try_lock() {
            Ok(()) => return Some(f),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5))
            }
            Err(_) => return None,
        }
    }
}

impl MoveLock {
    /// Take the lock, waiting at most the lock wait (10 s; the test hook [`LOCK_WAIT_HOOK`]).
    /// `Err` says why it was not taken (held by another process, or the file could not be created).
    pub fn acquire(repo_root: &Path, purpose: &str) -> Result<MoveLock, String> {
        Self::acquire_within(repo_root, purpose, lock_wait())
    }

    fn acquire_within(repo_root: &Path, purpose: &str, wait: Duration) -> Result<MoveLock, String> {
        let path = lock_path(repo_root);
        let deadline = Instant::now() + wait;
        loop {
            match try_create_lock(&path, purpose) {
                Ok(l) => return Ok(l),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if take_over_if_stale(&path) {
                        continue;
                    }
                    if Instant::now() >= deadline {
                        return Err(holder_words(&path));
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                // (F57-4) the gate is busy (another process creates, takes over or releases the
                // lock now), or the file this creator wrote vanished under it: nothing was created
                // - wait, then try again or report the holder
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return Err(holder_words(&path));
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    return Err(format!(
                        "the move lock {} could not be created ({e})",
                        path.display()
                    ))
                }
            }
        }
    }
}

/// How long a process waits for the move lock.
fn lock_wait() -> Duration {
    let ms = c3_core::test_hooks::hook(LOCK_WAIT_HOOK)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(LOCK_WAIT_DEFAULT_MS);
    Duration::from_millis(ms)
}

/// Where the move lock of `repo_root` lives: `<git common dir>/c3-state-move-<hash>.lock`, or the
/// temp directory outside a git repository.
fn lock_path(repo_root: &Path) -> PathBuf {
    let key = std::fs::canonicalize(repo_root)
        .map(crate::providers::dunce_simplify)
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let mut key = key.to_string_lossy().to_string();
    if cfg!(any(windows, target_os = "macos")) {
        key = key.to_lowercase();
    }
    let hash = c3_core::sha256_hex(key.as_bytes());
    let name = format!("c3-state-move-{}.lock", &hash[..12]);
    match git_common_dir(repo_root) {
        Some(dir) => dir.join(name),
        None => std::env::temp_dir().join(name),
    }
}

/// The repository's git common dir, read from the files git keeps (`.git` a directory; or a `.git`
/// file naming a worktree's git dir, whose `commondir` names the common one).
pub(crate) fn git_common_dir(repo_root: &Path) -> Option<PathBuf> {
    let dotgit = repo_root.join(".git");
    let meta = std::fs::metadata(&dotgit).ok()?;
    let gitdir = if meta.is_dir() {
        dotgit
    } else {
        let text = c3_core::run_fs::read_bounded_text(&dotgit).ok()?;
        let p = text
            .lines()
            .find_map(|l| l.trim().strip_prefix("gitdir:"))?
            .trim()
            .to_string();
        let p = PathBuf::from(p);
        if p.is_absolute() {
            p
        } else {
            repo_root.join(p)
        }
    };
    let common = match c3_core::run_fs::read_bounded_text(gitdir.join("commondir")) {
        Ok(c) => {
            let c = PathBuf::from(c.trim());
            if c.is_absolute() {
                c
            } else {
                gitdir.join(c)
            }
        }
        Err(_) => gitdir,
    };
    common.is_dir().then_some(common)
}

fn read_lock(path: &Path) -> Option<LockRec> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Create the lock file by exclusive create and write this process's record into it. (0.2.5,
/// acceptance F57-4) All of it under the [`takeover_gate`]: the gate is taken BEFORE the exclusive
/// create and held through the complete, flushed record - or, when the write fails, through the
/// removal of the file - and through a read-back that must find exactly this process's record in
/// the file; only then is the lock this process's. `Err` of kind `WouldBlock`: the gate was not
/// free within its bounded wait (nothing was created), or the file vanished before the read-back -
/// the caller waits and tries again. `AlreadyExists`: a lock file is there - or the file read back
/// holds another record (left as it is: it is not this process's) - the caller judges it or
/// reports "held".
fn try_create_lock(path: &Path, purpose: &str) -> std::io::Result<MoveLock> {
    use std::io::Write as _;
    let Some(_gate) = takeover_gate(path) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::WouldBlock,
            "the gate of the move lock is held by another c3 process",
        ));
    };
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    // (the race test pauses a creator here, inside the gate)
    hold_at(LOCK_CREATE_HOLD_HOOK);
    let me = std::process::id();
    let rec = LockRec {
        pid: me,
        start_time: crate::liveness::proc::process_start_iso(me).unwrap_or_default(),
        host: c3_core::host::machine_name(),
        created: chrono::Utc::now().to_rfc3339(),
        purpose: purpose.to_string(),
        token: uuid::Uuid::new_v4().to_string(),
    };
    let bytes = serde_json::to_vec(&rec).unwrap_or_default();
    if let Err(e) = f.write_all(&bytes).and_then(|()| f.flush()) {
        drop(f);
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    drop(f);
    // still under the gate: the file at the lock's path holds this process's record - else the
    // lock is not this process's (a write into a file that was unlinked meanwhile never counts)
    match std::fs::read(path) {
        Ok(now) if now == bytes => Ok(MoveLock {
            path: path.to_path_buf(),
            token: rec.token,
        }),
        Ok(_) => Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "the move lock file holds another process's record",
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(std::io::Error::new(
            std::io::ErrorKind::WouldBlock,
            "the move lock file vanished while it was created",
        )),
        Err(e) => {
            let _ = std::fs::remove_file(path);
            Err(e)
        }
    }
}

/// The age of a file by its modification time (`None` when it cannot be read).
fn file_age_secs(path: &Path) -> Option<u64> {
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    Some(
        std::time::SystemTime::now()
            .duration_since(modified)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    )
}

/// Remove a stale lock so the caller can retry the exclusive create: one whose owner is gone, one
/// whose owner cannot be shown alive (another host's) and is older than [`LOCK_STALE_SECS`], or one
/// that does not parse and is older than [`LOCK_GARBAGE_SECS`]. (R7b, F48-2) The lock of an owner
/// that is alive on this machine is NEVER taken over, whatever its age: the caller waits its bounded
/// wait and goes on without moving. The final compare and the removal happen under the
/// [`takeover_gate`]. Returns whether the caller should retry at once (taken away, or already
/// gone).
fn take_over_if_stale(path: &Path) -> bool {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
        Err(_) => return false,
    };
    if !lock_is_stale(&bytes, file_age_secs(path)) {
        return false;
    }
    // only the record that was judged is removed, and the compare and the removal are one step
    // among C3 processes ([`takeover_gate`]): another taker may have replaced it meanwhile
    let Some(_gate) = takeover_gate(path) else {
        return false;
    };
    match std::fs::read(path) {
        Ok(now) if now == bytes => std::fs::remove_file(path).is_ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        _ => false,
    }
}

/// The stale rule of [`take_over_if_stale`] on a lock file's bytes and its age, judged only.
fn lock_is_stale(bytes: &[u8], age: Option<u64>) -> bool {
    match serde_json::from_slice::<LockRec>(bytes) {
        Ok(rec) if lock_is_here(&rec) => {
            // (a pid reused - even by this process - has another start time: gone)
            !crate::liveness::proc::pid_alive(rec.pid, &rec.start_time)
        }
        Ok(_) => age.is_some_and(|a| a > LOCK_STALE_SECS),
        Err(_) => age.is_none_or(|a| a > lock_garbage_secs()),
    }
}

/// Whether a lock record is this machine's (an empty host counts as this machine's).
fn lock_is_here(rec: &LockRec) -> bool {
    rec.host.is_empty()
        || rec
            .host
            .eq_ignore_ascii_case(&c3_core::host::machine_name())
}

/// Who holds the lock, in words ([`lock_words`]).
fn holder_words(path: &Path) -> String {
    match read_lock(path) {
        Some(r) => lock_words(&r),
        None => "the move lock is held by another c3 process".to_string(),
    }
}

/// (0.2.5 D5) A lock record in words the operator can find its process by: the owner's pid, its
/// host when it is another host's lock, what it holds the lock for and since when (the time the
/// record was written, in UTC to the second). The record's own text is shown with every character
/// that garbles a line replaced by `?`.
fn lock_words(r: &LockRec) -> String {
    let plain = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if crate::unicode::garbles_a_line(c) {
                    '?'
                } else {
                    c
                }
            })
            .collect()
    };
    let host = if lock_is_here(r) {
        String::new()
    } else {
        format!(" on host {}", plain(&r.host))
    };
    let since = chrono::DateTime::parse_from_rfc3339(&r.created)
        .map(|t| {
            t.with_timezone(&chrono::Utc)
                .format("%Y-%m-%d %H:%M:%S UTC")
                .to_string()
        })
        .unwrap_or_else(|_| plain(&r.created));
    format!(
        "the move lock is held by c3 pid {}{host} ({}) since {since}",
        r.pid,
        plain(&r.purpose)
    )
}

/// (0.2.5 D5) Who holds the move lock of `repo_root` now, in [`lock_words`]' words; `None` when no
/// lock is there or the one there is stale (the next writing command takes it over). Read only -
/// `c3 doctor` names the holder in its line for the folder.
pub fn move_lock_holder(repo_root: &Path) -> Option<String> {
    let path = lock_path(repo_root);
    let bytes = std::fs::read(&path).ok()?;
    if lock_is_stale(&bytes, file_age_secs(&path)) {
        return None;
    }
    Some(match serde_json::from_slice::<LockRec>(&bytes) {
        Ok(r) => lock_words(&r),
        Err(_) => "the move lock is held by another c3 process".to_string(),
    })
}

// ------------------------------------------------------------------------------ the move

/// What [`migrate_legacy`] did.
#[derive(Debug, Clone, Default)]
pub struct Migration {
    /// `.eck/` was renamed to `.c3/`.
    pub moved: bool,
    /// The `.c3/` line was added to `.gitignore` (one of [`Migration::notes`] says so).
    pub gitignore_added: bool,
    /// One line per thing done or left.
    pub notes: Vec<String>,
    /// (S1 point 11) The move was due but could not be made now - a run may be live under `.eck/`,
    /// the move lock is held, a leftover could not be relocated, or the rename failed: why. `.eck/`
    /// was not renamed; the caller goes on with it for this run.
    pub deferred: Option<String>,
}

/// Move an existing `<repo>/.eck` to `<repo>/.c3` - once: only when `.c3` does not exist in any
/// form, `.eck` is a real directory (a link is refused and left untouched), and the switch allows
/// it ([`migration_enabled`]). (S2, F36-1) Under the [`MoveLock`]: the state is read again once the
/// lock is held (another process may have moved it), and a process that cannot take the lock in
/// the bounded wait reads it again too - `.c3/` there and `.eck/` gone means the move happened.
/// (S2, F36-6) Not while a run may be live under `.eck/` ([`live_run_under`], fail closed, checked
/// under the lock immediately before the rename). (S2, F36-2) The old tool's leftovers at the top
/// of the folder go to `legacy/` and its report `lastsnapshot/AnswerToSA.md` becomes
/// `last-report.md` INSIDE `.eck/` first (each step idempotent), and the rename of the folder is the
/// last step - so whatever is interrupted, a `.c3/` never holds the old tool's `anchor` at its top;
/// a leftover that cannot be relocated stops the move. Every rename error is followed by the same
/// re-read before anything is concluded. Anything that stops the move is reported as
/// [`Migration::deferred`] ("not now"). After the move `.c3/` is added to `.gitignore` (the `.eck/`
/// line is left alone). The caller keeps it out of the hook and of a C3 child.
pub fn migrate_legacy(repo_root: &Path) -> Migration {
    let mut out = Migration::default();
    let c3 = path(repo_root);
    let eck = legacy_path(repo_root);
    if NO_MOVE.load(std::sync::atomic::Ordering::SeqCst) || std::fs::symlink_metadata(&c3).is_ok() {
        return out;
    }
    let Ok(meta) = std::fs::symlink_metadata(&eck) else {
        return out;
    };
    if !migration_enabled() {
        return out;
    }
    if is_link(&meta) {
        out.notes.push(legacy_link_note(&eck));
        return out;
    }
    if !meta.is_dir() {
        return out;
    }
    let lock = match MoveLock::acquire(repo_root, "move") {
        Ok(l) => l,
        Err(why) => return after_failure(repo_root, out, why),
    };
    // the state again, under the lock and (R7b, F47-2) through the repository root's handle:
    // another process may have moved it meanwhile
    let root = match Root::open_anchor(repo_root) {
        Ok(r) => r,
        Err(e) => {
            out.deferred = Some(format!("the repository root {}", e.words()));
            return out;
        }
    };
    match contain::entry(root.dir(), OsStr::new(STATE_DIR)) {
        Ok(None) => {}
        Ok(Some(_)) => return out,
        Err(e) => {
            out.deferred = Some(format!("{STATE_DIR} cannot be read ({e})"));
            return out;
        }
    }
    let eck_dir = match contain::open_child(root.dir(), OsStr::new(LEGACY_STATE_DIR), false) {
        Ok(d) => d,
        Err(Step::Link { .. }) => {
            out.notes.push(legacy_link_note(&eck));
            return out;
        }
        Err(_) => return out,
    };
    if let Some(why) = live_run_under(repo_root, &eck) {
        out.deferred = Some(why);
        return out;
    }
    hold_inside_the_move();

    // The old tool's leftovers and report, relocated inside `.eck/` before the rename.
    let rel = relocate_leftovers(&eck_dir, LEGACY_STATE_DIR);
    // (Windows: a handle held on `.eck` would refuse its rename)
    drop(eck_dir);
    if let Some(why) = rel.blocked.clone() {
        out.notes.extend(rel.relocated_notes(LEGACY_STATE_DIR));
        out.notes.extend(rel.left);
        out.deferred = Some(why);
        return out;
    }
    if c3_core::test_hooks::hook(MOVE_KILL_HOOK).is_some() {
        std::process::exit(86);
    }
    let renamed = if c3_core::test_hooks::hook(RENAME_FAIL_HOOK).is_some() {
        Err(std::io::Error::other(format!(
            "simulated by {RENAME_FAIL_HOOK}"
        )))
    } else {
        rename_folder(&root)
    };
    // (R7b, F48-3) the move is complete: the marker goes in last, through `.c3/`'s handle
    if renamed.is_ok() {
        if let Ok(d) = open_state_folder(&root) {
            let _ = write_marker(&d);
        }
    }
    drop(root);
    if let Err(e) = renamed {
        drop(lock);
        out.notes.extend(rel.relocated_notes(LEGACY_STATE_DIR));
        out.notes.extend(rel.left);
        return after_failure(
            repo_root,
            out,
            format!(
                "the rename of {LEGACY_STATE_DIR}/ to {STATE_DIR}/ failed: {e}; nothing else was tried"
            ),
        );
    }
    out.moved = true;
    out.notes.push(format!(
        "moved {LEGACY_STATE_DIR}/ to {STATE_DIR}/ - C3's project folder is now {STATE_DIR}/"
    ));
    out.notes.extend(rel.relocated_notes(STATE_DIR));
    out.notes.extend(rel.left.iter().map(|l| relabel(l)));
    match ensure_gitignore(repo_root) {
        Ok(true) => {
            out.gitignore_added = true;
            out.notes.push(format!(
                "added `{GITIGNORE_LINE}` to .gitignore (the `{LEGACY_STATE_DIR}/` line is left as it is)"
            ))
        }
        Ok(false) => {}
        Err(e) => out
            .notes
            .push(format!("`{GITIGNORE_LINE}` not added to .gitignore: {e}")),
    }
    drop(lock);
    out
}

/// (R7b, F47-2) The rename of `.eck` to `.c3`, relative to the repository root's handle and never
/// over an existing name: immediately before it `.c3` must be absent and `.eck` a real directory,
/// both read through the root's handle without following them; the rename moves the entry `.eck`
/// itself (a link put there in the last instant would be moved as a link - its target never). The
/// mover holds the move lock, and (0.2.5, acceptance answer 2) no C3 process creates `.c3` beside a
/// real `.eck/` without holding that lock ([`state_folder`]), so no C3 writer can make `.c3` in that
/// instant - whatever its migration switch. An entry made there by something else (the operator,
/// another tool) is the rest: a directory is never renamed over an existing name on Windows; on
/// Unix `rename(2)` could replace only an EMPTY directory made at `.c3` in that same instant (a
/// non-empty one, or any other entry, makes it fail, and the failure is read like any other rename
/// error).
fn rename_folder(root: &Root) -> std::io::Result<()> {
    if contain::entry(root.dir(), OsStr::new(STATE_DIR))?.is_some() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            format!("{STATE_DIR} appeared meanwhile"),
        ));
    }
    if contain::entry(root.dir(), OsStr::new(LEGACY_STATE_DIR))? != Some(Kind::Dir) {
        return Err(std::io::Error::other(format!(
            "{LEGACY_STATE_DIR} is no longer a real directory"
        )));
    }
    contain::race_point("state-rename");
    root.dir().rename(LEGACY_STATE_DIR, root.dir(), STATE_DIR)
}

/// The note for a `.eck` that is a link.
fn legacy_link_note(eck: &Path) -> String {
    format!(
        "{LEGACY_STATE_DIR} is {} - not moved to {STATE_DIR}/ (C3 never moves a folder through a link); its target is untouched and a fresh {STATE_DIR}/ is used",
        link_words(eck)
    )
}

/// A note about `.eck/<x>` written before the rename, as it reads after it (`.c3/<x>`).
fn relabel(note: &str) -> String {
    note.replace(&format!("{LEGACY_STATE_DIR}/"), &format!("{STATE_DIR}/"))
}

/// (S2, F36-1) What a mover concludes when it could not take the lock or its rename failed: it reads
/// the state again first. `.c3` there (and `.eck` gone) - the move happened, or another `.c3`
/// exists: no deferral, the caller uses `.c3/`. `.eck` still a directory: deferred for `why`.
fn after_failure(repo_root: &Path, mut out: Migration, why: String) -> Migration {
    // `.c3` there: the move happened (or, with `.eck` still there too, both folders exist - nothing
    // is merged, C3 uses `.c3/` and `c3 doctor` says so)
    if std::fs::symlink_metadata(path(repo_root)).is_ok() {
        return out;
    }
    if std::fs::symlink_metadata(legacy_path(repo_root)).is_ok() {
        out.deferred = Some(why);
    }
    out
}

/// The test hook [`MOVE_HOLD_HOOK`]: hold this mover inside the move until the test releases it.
fn hold_inside_the_move() {
    hold_at(MOVE_HOLD_HOOK);
}

/// A hold hook ([`MOVE_HOLD_HOOK`], [`LOCK_CREATE_HOLD_HOOK`]): with the hook set to `<value>`,
/// create `<value>.held` and wait (at most 60 s) until `<value>` exists.
fn hold_at(hook: &str) {
    let Some(v) = c3_core::test_hooks::hook(hook) else {
        return;
    };
    let release = PathBuf::from(v.trim());
    let mut held = release.clone().into_os_string();
    held.push(".held");
    let _ = std::fs::write(PathBuf::from(held), std::process::id().to_string());
    let deadline = Instant::now() + Duration::from_secs(60);
    while !release.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// What [`relocate_leftovers`] did.
#[derive(Debug, Default)]
struct Relocation {
    /// The leftovers moved into `legacy/`.
    moved: Vec<String>,
    /// The report became `last-report.md`.
    report: bool,
    /// One line per thing left (labelled with the folder they were left in).
    left: Vec<String>,
    /// A leftover is still at the top of the folder: why (the folder's rename must not follow).
    blocked: Option<String>,
}

impl Relocation {
    /// The lines for what was moved, with the folder named `label` (where it is now).
    fn relocated_notes(&self, label: &str) -> Vec<String> {
        let mut v = Vec::new();
        if !self.moved.is_empty() {
            v.push(format!(
                "moved the old tool's {} to {label}/{LEGACY_SUBDIR}/ (C3 never reads them)",
                self.moved.join(", ")
            ));
        }
        if self.report {
            v.push(format!(
                "moved {label}/{}/{} to {label}/{LAST_REPORT}",
                LEGACY_REPORT[0], LEGACY_REPORT[1]
            ));
        }
        v
    }
}

/// (S2, F36-2/F36-3) Relocate the old tool's leftovers at the top of `folder` into
/// `folder/legacy/` and its report `folder/lastsnapshot/AnswerToSA.md` to `folder/last-report.md`.
/// Each step is idempotent (a step already made is skipped; a destination name that exists already
/// keeps its bytes and the leftover goes to the first free `<name>.<n>`), and none goes through a
/// link: a `legacy` or `lastsnapshot` that is a link stops that step and is reported. `label` names
/// the folder in the notes. (R7b, F47-2) Through handles: `folder` is the folder's handle, `legacy/`
/// is opened (created) once relative to it without following it, and every step is a rename
/// between those handles - a directory swapped for a link after it was opened cannot take a
/// leftover outside.
fn relocate_leftovers(folder: &Dir, label: &str) -> Relocation {
    let mut out = Relocation::default();
    let present = |d: &Dir, n: &str| contain::entry(d, OsStr::new(n)).ok().flatten().is_some();
    let mut legacy: Option<Result<Dir, String>> = None;
    for name in LEGACY_LEFTOVERS {
        if !present(folder, name) {
            continue;
        }
        let ready = legacy.get_or_insert_with(|| open_legacy(folder, label));
        let result = match ready {
            Err(why) => Err(why.clone()),
            Ok(dir) => {
                let mut dst = name.to_string();
                let mut n = 1;
                while present(dir, &dst) {
                    dst = format!("{name}.{n}");
                    n += 1;
                }
                folder
                    .rename(name, dir, &dst)
                    .map_err(|e| format!("could not move it to {label}/{LEGACY_SUBDIR}/ ({e})"))
            }
        };
        match result {
            Ok(()) => out.moved.push(name.to_string()),
            Err(why) => {
                out.left.push(format!("left {label}/{name}: {why}"));
                out.blocked.get_or_insert_with(|| {
                    format!("the old tool's {name} could not be moved to {label}/{LEGACY_SUBDIR}/ - {why}; the folder was not renamed")
                });
            }
        }
    }

    // The old tool's report becomes `last-report.md` - never taken through a linked `lastsnapshot`.
    let snap_link = |why: &Step| {
        format!(
            "left {label}/{}: it is {} - nothing is taken through it",
            LEGACY_REPORT[0],
            step_link_words(why)
        )
    };
    match contain::entry(folder, OsStr::new(LEGACY_REPORT[0])) {
        Ok(Some(Kind::Link { symlink, .. })) => out.left.push(snap_link(&Step::Link { symlink })),
        Ok(Some(Kind::Dir)) => {
            match contain::open_child(folder, OsStr::new(LEGACY_REPORT[0]), false) {
                Ok(snap) => {
                    contain::race_point("state-report");
                    let report = OsStr::new(LEGACY_REPORT[1]);
                    if contain::entry(&snap, report).ok().flatten() == Some(Kind::File) {
                        if present(folder, LAST_REPORT) {
                            out.left.push(format!(
                                "left {label}/{}/{}: {label}/{LAST_REPORT} exists already",
                                LEGACY_REPORT[0], LEGACY_REPORT[1]
                            ));
                        } else {
                            match snap.rename(report, folder, LAST_REPORT) {
                            Ok(()) => out.report = true,
                            Err(e) => out.left.push(format!(
                                "left {label}/{}/{}: could not move it to {label}/{LAST_REPORT} ({e})",
                                LEGACY_REPORT[0], LEGACY_REPORT[1]
                            )),
                        }
                        }
                    }
                }
                Err(why @ Step::Link { .. }) => out.left.push(snap_link(&why)),
                Err(_) => {}
            }
        }
        _ => {}
    }
    out
}

/// The old tool's `legacy/` in `folder`, opened (created when missing) relative to the folder's
/// handle without following it; `Err` says why nothing may be moved into it.
fn open_legacy(folder: &Dir, label: &str) -> Result<Dir, String> {
    let d = match contain::open_child(folder, OsStr::new(LEGACY_SUBDIR), true) {
        Ok(d) => d,
        Err(why @ Step::Link { .. }) => {
            return Err(format!(
                "{label}/{LEGACY_SUBDIR} is {} - never written through",
                step_link_words(&why)
            ))
        }
        Err(Step::NotDir) => {
            return Err(format!(
                "{label}/{LEGACY_SUBDIR} is not a plain directory - never written through"
            ))
        }
        Err(Step::Create(e)) => {
            return Err(format!("could not create {label}/{LEGACY_SUBDIR}/ ({e})"))
        }
        Err(why) => return Err(format!("{label}/{LEGACY_SUBDIR} {why}")),
    };
    // (the race tests swap `legacy/` for a link here, between its check and the relocation)
    contain::race_point("state-relocate");
    Ok(d)
}

/// (S2, F36-2; R7b, F48-3) Finish a `.c3/` that is not marked finished ([`LAYOUT_MARKER`]): an S1
/// build's half-done move, a move killed before its marker, a folder an earlier build made. Under
/// the move lock, the old tool's `anchor`, `update_seq` and `telemetry_queue.json` at its top - a
/// lone `anchor` too - go to `.c3/legacy/` and `lastsnapshot/AnswerToSA.md` becomes
/// `last-report.md`; then the marker is written. A leftover that cannot be relocated leaves the
/// folder unmarked (the next writing command tries again). Nothing happens for a marked folder, so
/// C3's own `anchor` - written into a marked folder, or moved in by the cache move after this - is
/// never sent to `legacy/`.
fn finish_half_done(repo_root: &Path) -> Vec<String> {
    let c3 = path(repo_root);
    if !real_dir(&c3) || is_finished(&c3) {
        return Vec::new();
    }
    let _lock = match MoveLock::acquire(repo_root, "finish a half-done move") {
        Ok(l) => l,
        Err(why) => {
            return vec![format!(
                "the old tool's files at the top of {STATE_DIR}/ were not moved now ({why})"
            )]
        }
    };
    // (R7b, F47-2) under the lock, through `.c3/`'s handle (never followed)
    let Some(folder) = Root::open_anchor(repo_root)
        .ok()
        .and_then(|r| contain::open_child(r.dir(), OsStr::new(STATE_DIR), false).ok())
    else {
        return Vec::new();
    };
    if contain::entry(&folder, OsStr::new(LAYOUT_MARKER))
        .ok()
        .flatten()
        .is_some()
    {
        return Vec::new();
    }
    let rel = relocate_leftovers(&folder, STATE_DIR);
    let mut v: Vec<String> = rel
        .relocated_notes(STATE_DIR)
        .into_iter()
        .map(|n| format!("finished the move an earlier C3 left half done: {n}"))
        .collect();
    v.extend(rel.left);
    if rel.blocked.is_none() {
        if let Err(e) = write_marker(&folder) {
            v.push(format!(
                "{STATE_DIR}/{LAYOUT_MARKER} could not be written ({e}); the next writing command finishes the folder"
            ));
        }
    }
    v
}

// ------------------------------------------------------------------------------ the live-run guard

/// (S1 point 11, S2 F36-6) Why the legacy folder may not be moved now: a run may be live in a task
/// directory under `dir` (searched three levels deep) - a detached consultation (its status
/// records), a consultation holding its task's ownership lock, an interrupted consultation (an
/// active recovery record) or a work run (its `run.json` with a live owner). FAIL CLOSED: a
/// directory that cannot be listed, a record that cannot be read and an owner whose start time
/// cannot be read all mean "a run may be live", and so does a directory behind a link (never walked,
/// so what runs there cannot be seen). `None` only when the whole walk saw nothing live.
pub fn live_run_under(repo_root: &Path, dir: &Path) -> Option<String> {
    walk_runs(repo_root, dir, 3)
}

fn walk_runs(repo_root: &Path, d: &Path, depth: usize) -> Option<String> {
    let may = |what: String| Some(format!("{what} - a run may be live there"));
    let rd = match read_dir_checked(d) {
        Ok(rd) => rd,
        Err(e) => return may(format!("{} cannot be listed ({e})", shown(repo_root, d))),
    };
    let mut subdirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in rd {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                return may(format!(
                    "an entry of {} cannot be read ({e})",
                    shown(repo_root, d)
                ))
            }
        };
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let m = match std::fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(e) => return may(format!("{} cannot be read ({e})", shown(repo_root, &p))),
        };
        if is_link(&m) {
            if NOT_RUN_PLACES.contains(&name.as_str()) {
                continue;
            }
            // a directory behind a link is never walked - what runs there cannot be seen
            if std::fs::metadata(&p).map(|t| t.is_dir()).unwrap_or(true) {
                // (R7b, F48-5) by design: the link blocks the move until it is gone; it is named
                return may(format!(
                    "{} is {} and the runs behind it are not checked (remove that link, or put a real directory in its place, and the move goes on)",
                    shown(repo_root, &p),
                    link_words(&p)
                ));
            }
            continue;
        }
        if m.is_dir() {
            subdirs.push((name, p));
        }
    }
    subdirs.sort();
    for (name, task_dir) in subdirs {
        if let Some(why) = task_may_be_live(repo_root, &task_dir) {
            return Some(why);
        }
        // not a place where task directories live
        let skip = NOT_RUN_PLACES.contains(&name.as_str()) || name == "work" || name == "handoffs";
        if depth > 1 && !skip {
            if let Some(why) = walk_runs(repo_root, &task_dir, depth - 1) {
                return Some(why);
            }
        }
    }
    None
}

/// `read_dir`, with the test hook [`UNREADABLE_HOOK`] (a directory of that name cannot be listed).
fn read_dir_checked(d: &Path) -> std::io::Result<std::fs::ReadDir> {
    if let Some(name) = c3_core::test_hooks::hook(UNREADABLE_HOOK) {
        let hit = d
            .file_name()
            .is_some_and(|n| names_equal(&n.to_string_lossy(), name.trim()));
        if hit {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("access is denied (test hook {UNREADABLE_HOOK})"),
            ));
        }
    }
    std::fs::read_dir(d)
}

/// Whether one task directory may hold a live run (see [`live_run_under`]): `Some(why)` when it
/// does or cannot be told.
fn task_may_be_live(repo_root: &Path, task_dir: &Path) -> Option<String> {
    let shown_t = shown(repo_root, task_dir);
    let live = || Some(format!("a run is live under {shown_t}"));
    let unknown = |what: String| Some(format!("{what} - a run may be live under {shown_t}"));
    if crate::consult::detach::detached_run_may_be_live(task_dir) {
        return live();
    }
    // the task directory's own recovery records (a kill copy in the codex home holds nothing open
    // under the folder)
    let pending = crate::liveness::pending::pending_paths_with(task_dir, None);
    if let Some(e) = pending.error {
        return unknown(format!("its recovery records cannot be listed ({e})"));
    }
    for p in pending.paths {
        let rd = crate::liveness::pending::read_pending_file(&p);
        match rd.record {
            Some(record) => {
                if crate::liveness::pending::test_pending_active(&record, &p).active {
                    return live();
                }
            }
            None if rd.exists => {
                return unknown(format!(
                    "the recovery record {} cannot be read ({})",
                    shown(repo_root, &p),
                    rd.error.unwrap_or_default()
                ))
            }
            None => {}
        }
    }
    let work_root = task_dir.join("work");
    match crate::work::record::run_dirs(&work_root) {
        Err(e) => return unknown(e),
        Ok(dirs) => {
            for (_, run_dir) in dirs {
                match crate::work::record::read_record(&run_dir) {
                    Err(e) => return unknown(e),
                    Ok(Some(rec)) if work_run_may_be_live(&rec) => return live(),
                    Ok(_) => {}
                }
            }
        }
    }
    match ownership_lock_held(task_dir) {
        Ok(true) => live(),
        Ok(false) => None,
        Err(e) => unknown(format!("its ownership lock cannot be checked ({e})")),
    }
}

/// A work run's record names a live owner - or one whose identity cannot be read (fail closed).
fn work_run_may_be_live(rec: &crate::work::record::RunRecord) -> bool {
    if crate::work::record::is_live(rec) {
        return true;
    }
    crate::work::record::is_pending(&rec.status)
        && rec
            .pid
            .is_some_and(|p| p > 0 && owner_cannot_be_read(p as u32))
}

/// (S2, F36-6) A process that exists but whose start time cannot be read. On Windows the liveness
/// rule already reads that as alive (access denied gives an empty start time); on Linux an
/// unreadable `/proc/<pid>/stat` reads as "no such process", so the pid's own entry decides.
#[cfg(unix)]
fn owner_cannot_be_read(pid: u32) -> bool {
    if crate::liveness::proc::process_start_iso(pid).is_some() {
        return false;
    }
    if !Path::new("/proc/self").exists() {
        return false;
    }
    match std::fs::symlink_metadata(format!("/proc/{pid}")) {
        Ok(_) => true,
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

#[cfg(not(unix))]
fn owner_cannot_be_read(_pid: u32) -> bool {
    false
}

/// Whether a consultation holds the task's ownership lock (`.consult.lock`, owned by holding it
/// open): probed by opening it the way its owner does, never created. Only called under the move
/// lock, which no run of the legacy folder holds while it takes its task lock ([`begin_run`]).
fn ownership_lock_held(task_dir: &Path) -> Result<bool, String> {
    let p = task_dir.join(c3_core::store::OWNERSHIP_LOCK);
    match std::fs::symlink_metadata(&p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
        Ok(m) if is_link(&m) || !m.is_file() => {
            return Err(format!("{} is not a plain file", p.display()))
        }
        Ok(_) => {}
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x0000_0001;
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(FILE_SHARE_READ)
            .open(&p)
        {
            Ok(_) => Ok(false),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => match e.raw_os_error() {
                // ERROR_SHARING_VIOLATION / ERROR_LOCK_VIOLATION: held by its consultation
                Some(32) | Some(33) => Ok(true),
                _ => Err(e.to_string()),
            },
        }
    }
    #[cfg(not(windows))]
    {
        let f = match std::fs::OpenOptions::new().read(true).write(true).open(&p) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e.to_string()),
        };
        match f.try_lock() {
            Ok(()) => Ok(false),
            Err(std::fs::TryLockError::WouldBlock) => Ok(true),
            Err(std::fs::TryLockError::Error(e)) => Err(e.to_string()),
        }
    }
}

// ------------------------------------------------------------------------------ run starts

/// A consultation or work run that has started; the caller keeps it until the run's last record is
/// written.
#[derive(Debug)]
pub struct RunStart {
    /// (S2, F36-6) The folder's move lock of a run that starts with its records under the legacy
    /// folder, while it creates them ([`RunStart::recorded`] lets it go).
    lock: Option<MoveLock>,
    /// (0.3.0) The handles of the run's own directories: its files are written through them
    /// ([`c3_core::run_fs`]).
    _held: Held,
}

impl RunStart {
    /// The run's first live record is written: a mover sees it now, and the move lock goes.
    pub fn recorded(&mut self) {
        self.lock = None;
    }
}

/// (S2, F36-6) Before a consultation or work run creates its records under `collab_root`: when that
/// lies in the legacy folder `.eck/`, take the move lock (a bounded wait) and check under it that
/// `.eck/` is still the folder - so the run cannot begin between a mover's live-run check and its
/// rename (on Unix an open file does not stop a rename; this does). Elsewhere, and inside a C3 child
/// (which never moves the folder), nothing is taken. `Err` (nothing was started) when the lock
/// cannot be taken or the folder moved to `.c3/` while the run was being prepared.
///
/// (R7b, F48-1) First, in every case: a collab directory that reaches into C3's folder through a
/// link ([`folder_link_problem`]: `.c3` or `.eck` itself a link, or an alias) refuses the run with
/// one line and nothing is created. A collab directory inside `.c3/` is then created through
/// handles ([`prepare_dir`]: never through a link, `.c3/` itself fresh with its marker - never inside
/// a C3 child), so the run's own directories are made in a real directory of the folder.
///
/// (0.2.5, acceptance F57-6) Then the run's own directories: the task directory `<collab>/<task>`
/// and each of `dirs` below it (`handoffs` for a consultation, a detached run and a panel; `work`
/// for a work run) are made ready by [`run_dirs`] - inside C3's folder through handles, a link at
/// either refusing the run before anything is written (under the move lock for a run under
/// `.eck/`). The callers create none of these directories themselves.
pub fn begin_run(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    dirs: &[&str],
) -> Result<RunStart, String> {
    if let Some(why) = folder_link_problem(repo_root, collab_root) {
        return Err(format!("{why}; nothing was started"));
    }
    let start = |lock: Option<MoveLock>| -> Result<RunStart, String> {
        let held = run_dirs(repo_root, collab_root, task, dirs)
            .map_err(|why| format!("{why}; nothing was started"))?;
        contain::race_point("run-started");
        crate::dashboard::projects::record(repo_root, collab_root);
        Ok(RunStart { lock, _held: held })
    };
    if crate::engines::child_or_reviewer_worktree().is_some() {
        return start(None);
    }
    match split_state_path(repo_root, collab_root) {
        Some((StateName::Legacy, _)) => {}
        Some((StateName::Current, _)) | None => return start(None),
    }
    let eck = legacy_path(repo_root);
    if !real_dir(&eck) && !real_dir(&path(repo_root)) {
        // no folder at all: nothing a mover could take away (and C3 never creates `.eck/` again:
        // [`run_dirs`] refuses)
        return start(None);
    }
    let lock = MoveLock::acquire(repo_root, "run start").map_err(|why| {
        format!(
            "the project folder {LEGACY_STATE_DIR}/ is being moved by another c3 process ({why}); nothing was started - try again"
        )
    })?;
    if !real_dir(&eck) {
        return Err(format!(
            "the project folder moved from {LEGACY_STATE_DIR}/ to {STATE_DIR}/ while this run was being prepared; nothing was started - run it again (its records go to {})",
            shown(repo_root, &moved_with_folder(repo_root, collab_root))
        ));
    }
    start(Some(lock))
}

/// (0.2.5, acceptance F57-6) The task directory `<collab_root>/<task>` and each of `dirs` below it
/// made ready for a run's records. Inside C3's project folder (the collab root lies in `.c3/` or in
/// the legacy `.eck/`) through handles from the repository root: the collab root as [`prepare_dir`]
/// makes it, then the task directory relative to the collab root's handle and each of `dirs`
/// relative to the task directory's, created when missing and opened WITHOUT following them - a
/// link (a symlink, a junction or another reparse point) or anything else that is not a real
/// directory at either refuses, in one line that names it, before anything is written there (its
/// target is untouched). Before this, the callers appended `<task>/handoffs` to a checked collab
/// root and created it with `create_dir_all`: a task directory that already was a link sent the
/// handoff, the reply, the events, the task lock and the ledger wherever it pointed.
///
/// A collab root OUTSIDE the folder gets the same care for what lies below it (the coordinator's
/// reading of F57-6: a linked task directory is no safer under the default `.collab/`, which is
/// tracked content and so can arrive with a clone, than under `.c3/`):
/// - inside the repository (the default `.collab/`): every component from the repository root
///   down to the collab root, then the task directory and each of `dirs`, is created when missing
///   and opened without following it - a link at any of them refuses the run. (F60-1) That holds
///   for the collab root itself only because the path arrives here as it is NAMED: the commands'
///   resolver does not resolve a link below the repository root ([`linked_below_root`]);
/// - outside the repository (a `--collab-dir` elsewhere): the collab root ITSELF is the operator's
///   own anchor, created by path and followed as given (F52-3); the task directory and each of
///   `dirs` below it are opened without following them, and a link there refuses.
///
/// [`begin_run`] calls this for a single run, a detached run, a panel and a work run; a panel
/// member, whose panel made these directories under the move lock, calls it itself, as do the
/// background of a detached run and of a detached work run.
///
/// (0.3.0) The handles are not dropped: `Ok` holds the task directory and each of `dirs` for
/// [`c3_core::run_fs`], through which the run's later files go, so a directory swapped for a link
/// AFTER this check redirects none of them (the promise and its limits are said there).
///
/// One binding per process: when this process holds the task directory already (a panel member and
/// the background of a detached run come here twice), [`same_run_dirs`] takes that one.
pub fn run_dirs(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    dirs: &[&str],
) -> Result<Held, String> {
    let plain = |n: &str| contain::components(Path::new(n)).is_some_and(|c| c.len() == 1);
    if let Some(bad) = std::iter::once(task)
        .chain(dirs.iter().copied())
        .find(|n| !plain(n))
    {
        return Err(format!("'{bad}' is not one plain directory name"));
    }
    let named = collab_root.join(task);
    let first = run_fs::held_at(&named)
        .map_err(|e| format!("{} could not be held ({e})", shown(repo_root, &named)))?;
    if let Some(first) = first {
        return same_run_dirs(repo_root, collab_root, &named, first, dirs);
    }
    if split_state_path(repo_root, collab_root).is_none() {
        // outside C3's project folder: where the collab root lives decides how IT is reached,
        // never whether what lies below it is followed
        let (base, base_path) = match repo_relative_normal(repo_root, collab_root) {
            Some(rel) => {
                let root = Root::open_anchor(repo_root).map_err(|e| {
                    format!("the repository root {} - nothing was written", e.words())
                })?;
                let mut cur = root
                    .dir()
                    .try_clone()
                    .map_err(|e| format!("the repository root could not be opened ({e})"))?;
                let mut cur_path = repo_root.to_path_buf();
                for comp in rel.split('/').filter(|c| !c.is_empty()) {
                    cur_path.push(comp);
                    cur = run_dir(repo_root, &cur, &cur_path, true)?;
                }
                (cur, cur_path)
            }
            None => {
                std::fs::create_dir_all(collab_root)
                    .map_err(|e| format!("could not create {} ({e})", collab_root.display()))?;
                let d = Dir::open_ambient_dir(collab_root, cap_std::ambient_authority())
                    .map_err(|e| format!("could not open {} ({e})", collab_root.display()))?;
                (d, collab_root.to_path_buf())
            }
        };
        let task_path = base_path.join(task);
        return hold_run_dirs(repo_root, &base, &task_path, &collab_root.join(task), dirs);
    }
    let (collab, cur_path) = open_write_dir(repo_root, collab_root)?;
    hold_run_dirs(
        repo_root,
        &collab,
        &cur_path.join(task),
        &collab_root.join(task),
        dirs,
    )
}

/// [`run_dirs`] in a process that holds the task directory already (`first`, at `named`): nothing is
/// created, and each path must still lead to the directory that is held. Anything else there by now
/// (nothing, a link, another directory) refuses, so no record goes into a directory that was not
/// the one checked first.
fn same_run_dirs(
    repo_root: &Path,
    collab_root: &Path,
    named: &Path,
    first: Dir,
    dirs: &[&str],
) -> Result<Held, String> {
    let not_held =
        |p: &Path, e: std::io::Error| format!("{} could not be held ({e})", shown(repo_root, p));
    let still = |parent: &Dir, p: &Path, first: &Dir| -> Result<(), String> {
        let now = run_dir(repo_root, parent, p, false)?;
        let id = |d: &Dir| contain::dir_id(d).map_err(|e| not_held(p, e));
        if id(&now)? == id(first)? {
            return Ok(());
        }
        Err(format!(
            "{} is not the directory this process checked at its start any more - C3 never writes a run's records into another one",
            shown(repo_root, p)
        ))
    };
    let collab = Dir::open_ambient_dir(collab_root, cap_std::ambient_authority())
        .map_err(|e| not_held(collab_root, e))?;
    still(&collab, named, &first)?;
    let mut held = Held::default();
    for d in dirs {
        let p = named.join(d);
        let dir = match run_fs::held_at(&p).map_err(|e| not_held(&p, e))? {
            Some(dir) => {
                still(&first, &p, &dir)?;
                dir
            }
            None => run_dir(repo_root, &first, &p, false)?,
        };
        held.join(run_fs::hold(&p, dir));
    }
    held.join(run_fs::hold(named, first));
    Ok(held)
}

/// The last step of [`run_dirs`]: the task directory `task_path` in `collab` and each of `dirs` in
/// it, opened and held - also under `named`, the path the run writes by, where that is another
/// spelling.
fn hold_run_dirs(
    repo_root: &Path,
    collab: &Dir,
    task_path: &Path,
    named: &Path,
    dirs: &[&str],
) -> Result<Held, String> {
    let mut held = Held::default();
    let mut hold = |at: &Path, name: &Path, dir: &Dir| -> Result<(), String> {
        let own = || {
            dir.try_clone()
                .map_err(|e| format!("{} could not be held ({e})", shown(repo_root, at)))
        };
        held.join(run_fs::hold(at, own()?));
        if name != at {
            held.join(run_fs::hold(name, own()?));
        }
        Ok(())
    };
    let task_dir = run_dir(repo_root, collab, task_path, true)?;
    hold(task_path, named, &task_dir)?;
    for d in dirs {
        let dir = run_dir(repo_root, &task_dir, &task_path.join(d), true)?;
        hold(&task_path.join(d), &named.join(d), &dir)?;
    }
    Ok(held)
}

/// (0.3.0) What a command that is not a run (a status reader, a kick, `c3 findings`, a resume)
/// holds of a task's directories while it works on them: the task directory and those of `dirs`
/// that are there. Nothing is created and nothing refuses. When the task directory or one of `dirs`
/// is a link, NOTHING is held and the whole command goes by path: a held task directory would refuse
/// the link below it.
pub fn hold_task(collab_root: &Path, task: &str, dirs: &[&str]) -> Held {
    let mut held = Held::default();
    let Ok(collab) = Dir::open_ambient_dir(collab_root, cap_std::ambient_authority()) else {
        return held;
    };
    let Ok(task_dir) = contain::open_child(&collab, OsStr::new(task), false) else {
        return held;
    };
    let task_path = collab_root.join(task);
    for d in dirs {
        match contain::open_child(&task_dir, OsStr::new(d), false) {
            Ok(dir) => held.join(run_fs::hold(&task_path.join(d), dir)),
            Err(Step::Missing) => {}
            Err(_) => return Held::default(),
        }
    }
    held.join(run_fs::hold(&task_path, task_dir));
    held
}

/// Wait for `pause` with the directories of [`hold_task`] held. Windows lets nobody rename a held
/// directory, so there they are let go meanwhile and taken again (`hold`); `Err`: one of `dirs` is
/// not the directory it was before.
pub(crate) fn pause_held(
    held: Held,
    hold: &dyn Fn() -> Held,
    dirs: &[&Path],
    pause: std::time::Duration,
) -> Result<Held, String> {
    if !cfg!(windows) {
        std::thread::sleep(pause);
        return Ok(held);
    }
    let id = |d: &Path| {
        let dir = run_fs::held_at(d).ok().flatten()?;
        contain::dir_id(&dir).ok()
    };
    let before: Vec<_> = dirs.iter().map(|d| id(d)).collect();
    drop(held);
    std::thread::sleep(pause);
    let held = hold();
    for (d, was) in dirs.iter().zip(before) {
        if was.is_some() && id(d) != was {
            return Err(format!(
                "{} is not the directory this wait began with any more; stopped waiting, no run was touched",
                d.display()
            ));
        }
    }
    Ok(held)
}

/// One directory of [`run_dirs`]: the last name of its path `p` in `parent`, created when missing and
/// `create`, opened without following it.
fn run_dir(repo_root: &Path, parent: &Dir, p: &Path, create: bool) -> Result<Dir, String> {
    match contain::open_child(parent, p.file_name().unwrap_or_default(), create) {
        Ok(d) => Ok(d),
        Err(Step::Link { .. }) => Err(format!(
            "{} is {} - C3 never writes a run's records through a link (its target is untouched)",
            shown(repo_root, p),
            link_words(p)
        )),
        Err(why) => Err(format!("{} {why}", shown(repo_root, p))),
    }
}

// ------------------------------------------------------------------------------ collab paths

/// Which of the two folders a path starts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StateName {
    Current,
    Legacy,
}

/// (S2, F36-5) `p` (a relative path against `repo_root`) as a repo-relative `/`-separated path with
/// `.` and `..` resolved lexically; `None` when it does not lie in the repository. When the text
/// does not show it in the repository, the canonical forms are compared (a CI runner's 8.3 short
/// TEMP path, a temp directory reached through a link).
fn repo_relative_normal(repo_root: &Path, p: &Path) -> Option<String> {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        repo_root.join(p)
    };
    let abs = lexical(&abs);
    let root = lexical(repo_root);
    if let Some(r) = c3_core::paths::repo_relative(&root, &abs) {
        return Some(r);
    }
    // (0.2.5, F60-2) a link BELOW the repository root never decides where a path lies: a spelling
    // that is not a textual prefix of the root (a verbatim `\\?\` path, an 8.3 name or a link above
    // the root) is taken as it is named, not through a canonical form that followed the link
    if let Some(named) = linked_below_root(repo_root, &abs) {
        return c3_core::paths::repo_relative(&root, &lexical(&named));
    }
    let croot = canonical_prefix(&root)?;
    let cabs = canonical_prefix(&abs)?;
    c3_core::paths::repo_relative(&croot, &cabs)
}

/// (0.2.5, F60-1/F60-2) `p` (a relative path against `repo_root`) spelled from the repository root
/// AS IT IS NAMED, when a component of it below the root is a link (a symlink, a junction or
/// another reparse point): the repository root joined with the names after the shortest prefix of
/// the path that IS the repository root - by text, else by canonical form (an 8.3 short name, a
/// verbatim `\\?\` spelling, a link ABOVE the root). `None` when no prefix of the path is the
/// repository root, or nothing on it below the root is a link.
///
/// Why: a canonical form follows every link. A collab root that is a link out of the repository
/// would read as a directory OUTSIDE it - the operator's own anchor, which a run follows - and the
/// run's records would go wherever a link that arrived with a clone points. The commands' resolver
/// ([`crate::providers::resolve_collab_root`]) and [`repo_relative_normal`] keep such a path as it
/// is named, so every run start meets the link itself and refuses it ([`run_dirs`],
/// [`open_write_dir`]); a reader still reads through it by path.
pub fn linked_below_root(repo_root: &Path, p: &Path) -> Option<PathBuf> {
    let abs = lexical(&if p.is_absolute() {
        p.to_path_buf()
    } else {
        repo_root.join(p)
    });
    let root = lexical(repo_root);
    let rel = match c3_core::paths::repo_relative(&root, &abs) {
        Some(r) => r,
        None => named_below(&canonical_prefix(&root)?, &abs)?,
    };
    let mut cur = repo_root.to_path_buf();
    let (mut linked, mut gone) = (false, false);
    for part in rel.split('/').filter(|s| !s.is_empty()) {
        cur.push(part);
        if linked || gone {
            continue;
        }
        match std::fs::symlink_metadata(&cur) {
            Ok(m) => linked = is_link(&m),
            // nothing there: nothing below it exists, so nothing below it is a link
            Err(_) => gone = true,
        }
    }
    linked.then_some(cur)
}

/// The names of `abs` after its SHORTEST prefix whose canonical form is `croot`, `/`-separated;
/// `None` when no existing prefix of it is that directory.
fn named_below(croot: &Path, abs: &Path) -> Option<String> {
    let mut prefixes: Vec<&Path> = abs.ancestors().collect();
    prefixes.reverse();
    for pre in prefixes {
        // a prefix that does not exist: no longer one does
        let c = std::fs::canonicalize(pre).ok()?;
        if crate::providers::dunce_simplify(c) == croot {
            let rest = abs.strip_prefix(pre).ok()?;
            let names: Vec<String> = rest
                .components()
                .filter_map(|c| match c {
                    Component::Normal(n) => Some(n.to_string_lossy().to_string()),
                    _ => None,
                })
                .collect();
            return Some(names.join("/"));
        }
    }
    None
}

/// `p` with `.` dropped and `..` taking the previous component away (never above the root), and
/// (R7b, F47-3) each name as the file system resolves it ([`fs_name`]).
/// (0.2.5, F61-3) `c3 work` takes its collab path through this before it uses it: a collab path
/// is CLASSIFIED by text ([`repo_relative_normal`]), while the file system applies `..` to the
/// target of a link before it (on Windows the path API resolves it by text already) - so
/// `link/../.collab` was checked as the repository's `.collab` and written beside the link's
/// target. By text in both, the directory a run start checks is the directory the run writes.
/// (F62-2) The commands' resolver ([`crate::providers::resolve_collab_root`]) does the same before
/// its link check and its canonical form - consult, panel, detach and work name one directory.
pub(crate) fn lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                }
            }
            Component::Normal(n) => out.push(fs_name(n)),
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// (R7b, F47-3) A path component as the file system resolves it: on Windows trailing dots and
/// spaces name the same entry (`.eck.`, `.c3 ` are `.eck` and `.c3`), so they are dropped before a
/// name is compared or joined; a component that is nothing but dots and spaces is kept as it is.
/// Elsewhere such a name is another entry and stays exact.
fn fs_name(n: &std::ffi::OsStr) -> std::ffi::OsString {
    if cfg!(windows) {
        if let Some(s) = n.to_str() {
            let t = s.trim_end_matches(['.', ' ']);
            if !t.is_empty() {
                return t.into();
            }
        }
    }
    n.to_os_string()
}

/// The canonical form of the longest existing ancestor of `p`, with the rest appended.
fn canonical_prefix(p: &Path) -> Option<PathBuf> {
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(c) = std::fs::canonicalize(&cur) {
            let mut out = crate::providers::dunce_simplify(c);
            for part in rest.iter().rev() {
                out.push(part);
            }
            return Some(out);
        }
        rest.push(cur.file_name()?.to_os_string());
        if !cur.pop() {
            return None;
        }
    }
}

/// The folder a path lies in (`.c3` or `.eck` at the repository root, compared the way the file
/// system compares names) and the rest of the path below it (`/`-separated). (S2, F36-5) The path
/// is normalised first ([`repo_relative_normal`]): `sub/../.eck/collab`, `./.eck/collab`,
/// `.c3/../.eck/collab` and the absolute form all lie in `.eck`.
///
/// (R7b, F48-4) A path whose text names neither folder is classified by IDENTITY too: the longest
/// existing prefix of it in the repository is compared with the existing `.c3` and `.eck` (their
/// canonical paths, and the directory identity of an open handle), so an 8.3 short name (`ECK~1`)
/// and an alias that is a link to the folder are the folder (an alias is then refused by every
/// writer, [`folder_link_problem`]).
fn split_state_path(repo_root: &Path, p: &Path) -> Option<(StateName, String)> {
    let rel = repo_relative_normal(repo_root, p)?;
    let parts: Vec<&str> = rel
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    let first = parts.first()?;
    let kind = if names_equal(first, STATE_DIR) {
        StateName::Current
    } else if names_equal(first, LEGACY_STATE_DIR) {
        StateName::Legacy
    } else {
        return split_by_identity(repo_root, &parts);
    };
    Some((kind, parts[1..].join("/")))
}

/// The identity half of [`split_state_path`]: the first existing prefix of `parts` (below the
/// repository root) that is the same directory as an existing `.c3` or `.eck`.
fn split_by_identity(repo_root: &Path, parts: &[&str]) -> Option<(StateName, String)> {
    let id = |p: &Path| Root::open_anchor(p).ok().map(|r| r.id());
    let canon = |p: &Path| {
        std::fs::canonicalize(p)
            .ok()
            .map(crate::providers::dunce_simplify)
    };
    let folders: Vec<(StateName, Option<PathBuf>, Option<contain::FileId>)> = [
        (StateName::Current, STATE_DIR),
        (StateName::Legacy, LEGACY_STATE_DIR),
    ]
    .into_iter()
    .filter_map(|(kind, name)| {
        let f = repo_root.join(name);
        std::fs::symlink_metadata(&f).ok()?;
        Some((kind, canon(&f), id(&f)))
    })
    .collect();
    if folders.is_empty() {
        return None;
    }
    let mut cur = repo_root.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        cur.push(part);
        if std::fs::symlink_metadata(&cur).is_err() {
            return None;
        }
        let (c, d) = (canon(&cur), id(&cur));
        for (kind, fc, fd) in &folders {
            let same = (c.is_some() && c == *fc) || (d.is_some() && d == *fd);
            if same {
                return Some((*kind, parts[i + 1..].join("/")));
            }
        }
    }
    None
}

/// `base` joined with a `/`-separated rest.
fn join_rest(base: &Path, rest: &str) -> PathBuf {
    let mut out = base.to_path_buf();
    for part in rest.split('/').filter(|s| !s.is_empty()) {
        out.push(part);
    }
    out
}

/// Set once by the SessionStart hook: no command of this process moves the folder.
static NO_MOVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The SessionStart hook calls this first: a collab path it resolves never moves the folder.
pub fn forbid_moves() {
    NO_MOVE.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// The lines [`note_once`] already printed in this process.
static NOTED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Print `line` to stderr once per process (`c3: <line>`); never in the hook (its stdout is the
/// session's context, its stderr nobody reads).
fn note_once(line: String) {
    if NO_MOVE.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    if let Ok(mut seen) = NOTED.lock() {
        if seen.contains(&line) {
            return;
        }
        eprintln!("c3: {line}");
        seen.push(line);
    }
}

/// (S1 point 11, S2 F36-4) The collab directory a command uses, from the path it was handed
/// (`given`, already joined to the repository root when it was relative) - NEVER moving anything.
/// This is the default every command resolves its collab directory through
/// ([`crate::providers::resolve_collab_root`], `c3 work`'s paths): CLI `--collab-dir`, the MCP
/// `collab_dir`, the hook's look for detached runs, `c3 providers`' ledger scan. Only a real
/// consultation or work start uses [`collab_dir_moving`].
///
/// (S2, F36-5) A path is normalised before it is classified (`.` and `..` resolved lexically, an
/// absolute path in the repository made relative, names compared the way the file system does):
///
/// * a path inside `.eck/` that does not exist while `.c3` does (or neither folder exists - a
///   collab path never creates a new `.eck/`): the same relative path under `.c3/`, said once;
/// * a path inside `.c3/` while `.c3` does not exist and `.eck/` does: the same relative path in
///   `.eck/`, silently (the folder has not moved);
/// * a path inside `.eck/` while `.eck/` exists and `.c3` does not: as given (normalised);
/// * with the switch off ([`migration_enabled`]): as given (normalised) - a collab directory the
///   caller places under `.eck/` is used there;
/// * every other path: exactly as given.
pub fn collab_dir(repo_root: &Path, given: PathBuf) -> PathBuf {
    resolve_collab(repo_root, given, false)
}

/// (S2, F36-4) [`collab_dir`] for a caller that starts a real consultation or work run (and so writes
/// into the collab directory): a path inside `.c3/` while `.c3` does not exist and `.eck/` does
/// makes the one-time move first ([`migrate_legacy`]; never by the hook, never inside a C3 child);
/// when it cannot be made now the legacy path is used for this run and said once. Every other case
/// is [`collab_dir`]'s.
pub fn collab_dir_moving(repo_root: &Path, given: PathBuf) -> PathBuf {
    resolve_collab(repo_root, given, true)
}

fn resolve_collab(repo_root: &Path, given: PathBuf, may_move: bool) -> PathBuf {
    let Some((kind, rest)) = split_state_path(repo_root, &given) else {
        return given;
    };
    let c3 = path(repo_root);
    let eck = legacy_path(repo_root);
    let normal = match kind {
        StateName::Current => join_rest(&c3, &rest),
        StateName::Legacy => join_rest(&eck, &rest),
    };
    if !migration_enabled() {
        return normal;
    }
    let c3_exists = std::fs::symlink_metadata(&c3).is_ok();
    match kind {
        StateName::Legacy => {
            if std::fs::symlink_metadata(&normal).is_ok() || (!c3_exists && eck.is_dir()) {
                return normal;
            }
            let mapped = join_rest(&c3, &rest);
            let why = if c3_exists {
                "since the project folder moved"
            } else {
                "(C3's project folder is .c3/)"
            };
            note_once(format!(
                "collab directory {} is {} {why}",
                shown(repo_root, &given),
                shown(repo_root, &mapped)
            ));
            mapped
        }
        StateName::Current => {
            if c3_exists || !eck.is_dir() {
                return normal;
            }
            let legacy = join_rest(&eck, &rest);
            if !may_move || NO_MOVE.load(std::sync::atomic::Ordering::SeqCst) {
                return legacy;
            }
            let why = if crate::engines::child_or_reviewer_worktree().is_some() {
                "inside a C3 child".to_string()
            } else {
                let m = migrate_legacy(repo_root);
                for n in &m.notes {
                    note_once(n.clone());
                }
                match m.deferred {
                    // moved (by this process or another) - or a link left alone, whose fresh `.c3/`
                    // is used
                    None => return normal,
                    Some(why) => why,
                }
            };
            note_once(format!(
                "the project folder could not be moved now ({why}); using {} for this run",
                shown(repo_root, &legacy)
            ));
            legacy
        }
    }
}

/// Whether two paths name the same directory (canonically; the paths as given when one cannot be
/// canonicalised).
fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// How a path is named in a note: repo-relative when it lies in the repository, else as given.
fn shown(repo_root: &Path, p: &Path) -> String {
    match c3_core::paths::repo_relative(repo_root, p) {
        Some(r) if !r.is_empty() => r,
        _ => p.display().to_string(),
    }
}

// ------------------------------------------------------------------------------ writes

/// The refusal for a link met on a write path.
fn link_refusal(repo_root: &Path, p: &Path) -> String {
    format!(
        "{} is {} - C3 never writes through a link; nothing was written",
        shown(repo_root, p),
        link_words(p)
    )
}

/// (S2, F36-1/F36-3) The directory `dir` made ready for a write NOW. A path inside `.eck/` that the
/// folder's move has carried to `.c3/` is taken there ([`moved_with_folder`]: a writer works from
/// the resolved state, never from a stale path). For a path inside either folder, the folder itself
/// must be a real directory - a link is refused, and a legacy folder that is gone is never created
/// again (its path is resolved once more, then it is an error) - and each missing directory below it
/// is created one level at a time, never through a link (an existing component that is a link is
/// refused). A path outside both folders is created as it is. Returns the directory to write into.
/// (R7b, F47-2) The walk and every creation go through handles from the repository root
/// ([`open_write_dir`]); a caller that then writes by path into the directory it got does so by
/// name (see the module doc for which do).
pub fn prepare_dir(repo_root: &Path, dir: &Path) -> Result<PathBuf, String> {
    open_write_dir(repo_root, dir).map(|(_, p)| p)
}

/// (R7b, F47-2) [`prepare_dir`] on handles: the directory's handle and its path. The repository
/// root is opened once as an anchor, the folder relative to it WITHOUT following it (a link or a
/// non-directory refuses; `.c3` is created when missing, `.eck` never), and each directory below
/// relative to its parent's handle the same way, created when missing.
fn open_write_dir(repo_root: &Path, dir: &Path) -> Result<(Dir, PathBuf), String> {
    for attempt in 0..2 {
        let p = moved_with_folder(repo_root, dir);
        let Some((kind, rest)) = split_state_path(repo_root, &p) else {
            std::fs::create_dir_all(&p).map_err(|e| format!("create {}: {e}", p.display()))?;
            let d = Dir::open_ambient_dir(&p, cap_std::ambient_authority())
                .map_err(|e| format!("create {}: {e}", p.display()))?;
            return Ok((d, p));
        };
        let root = Root::open_anchor(repo_root)
            .map_err(|e| format!("the repository root {} - nothing was written", e.words()))?;
        let name = match kind {
            StateName::Current => STATE_DIR,
            StateName::Legacy => LEGACY_STATE_DIR,
        };
        let mut cur_path = repo_root.join(name);
        // `.c3` is created when missing (fresh, with its marker; beside a real `.eck/` only under
        // the move lock - [`state_folder`]); `.eck` never is
        let opened = match kind {
            StateName::Current => match state_folder(repo_root, &root) {
                Ok((d, _)) => Ok(d),
                Err(FolderError::Step(s)) => Err(s),
                Err(FolderError::Held(why)) => {
                    return Err(format!(
                        "{STATE_DIR}/ could not be created now ({why}) - nothing was written"
                    ))
                }
                Err(FolderError::Child) => return Err(CHILD_REFUSAL.to_string()),
            },
            StateName::Legacy => contain::open_child(root.dir(), OsStr::new(name), false),
        };
        let mut cur = match opened {
            Ok(d) => d,
            Err(Step::Link { .. }) => return Err(link_refusal(repo_root, &cur_path)),
            Err(Step::NotDir) => {
                return Err(format!(
                    "{} is not a directory - nothing was written",
                    shown(repo_root, &cur_path)
                ))
            }
            Err(Step::Missing) if attempt == 0 => continue,
            Err(Step::Missing) => {
                return Err(format!(
                    "the project folder {LEGACY_STATE_DIR}/ is gone and {STATE_DIR}/ is not there - nothing was written (C3 never creates {LEGACY_STATE_DIR}/ again)"
                ))
            }
            Err(Step::Create(e)) => return Err(format!("create {STATE_DIR}/: {e}")),
            Err(why) => {
                return Err(format!(
                    "{} {why} - nothing was written",
                    shown(repo_root, &cur_path)
                ))
            }
        };
        let mut vanished = false;
        for part in rest.split('/').filter(|s| !s.is_empty()) {
            cur_path.push(part);
            cur = match contain::open_child(&cur, OsStr::new(part), true) {
                Ok(d) => d,
                Err(Step::Link { .. }) => return Err(link_refusal(repo_root, &cur_path)),
                Err(Step::NotDir) => {
                    return Err(format!(
                        "{} is not a directory - nothing was written",
                        shown(repo_root, &cur_path)
                    ))
                }
                // the folder was removed under this writer: resolve it again
                Err(Step::Create(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                    vanished = true;
                    break;
                }
                Err(Step::Missing) => {
                    vanished = true;
                    break;
                }
                Err(Step::Create(e)) => {
                    return Err(format!("create {}: {e}", shown(repo_root, &cur_path)))
                }
                Err(why) => return Err(format!("create {}: {why}", shown(repo_root, &cur_path))),
            };
        }
        if !vanished {
            return Ok((cur, cur_path));
        }
    }
    Err(format!(
        "{} could not be prepared: the project folder moved while it was written - nothing was written",
        shown(repo_root, dir)
    ))
}

/// (R7b, F47-2) What a file held before [`write_in`] replaces it, read through the same directory
/// handle: `Ok(None)` when it was not there, `Err` when it could not be read as text.
pub type Current = Result<Option<String>, String>;

/// (S2, F36-1/F36-3) Write the file `name` in the folder directory `dir` (prepared as by
/// [`prepare_dir`]): its bytes come from `content`, called with the file's path and (R7b) what the
/// file holds now, read through the directory's handle (so a read-modify-write reads the file it
/// writes). A file that is a link, or no regular file, is refused. (R7b, F47-2) Through handles:
/// the directory is reached by [`open_write_dir`] and the file published by a new temporary file
/// and a rename relative to that handle ([`contain::publish`]) - it REPLACES the file (a second
/// hard link of it never sees the write) and a directory swapped for a link meanwhile cannot take
/// it outside. When the folder was removed between the preparation and the write, the write is
/// made again at the folder's place now. Returns the file written. (0.2.5 D5) Before it writes, it
/// sweeps the directory of its own stale temporary files ([`is_write_temp_name`], unchanged for
/// [`WRITE_TEMP_STALE_SECS`] or more - a writer killed between its write and its rename left them)
/// through the same handle ([`contain::sweep_stale_temps`]: regular files only, no link followed,
/// every failure ignored).
pub fn write_in(
    repo_root: &Path,
    dir: &Path,
    name: &str,
    content: impl Fn(&Path, Current) -> Result<Vec<u8>, String>,
) -> Result<PathBuf, String> {
    let mut last = String::new();
    let leaf = OsStr::new(name);
    for _ in 0..2 {
        let (d, dpath) = open_write_dir(repo_root, dir)?;
        let f = dpath.join(name);
        let check = |_: contain::Stage| -> Result<(), String> {
            match contain::entry(&d, leaf) {
                Ok(Some(Kind::Link { .. })) => Err(link_refusal(repo_root, &f)),
                Ok(Some(Kind::File)) | Ok(None) => Ok(()),
                Ok(Some(_)) => Err(format!(
                    "write {}: it is not a regular file",
                    shown(repo_root, &f)
                )),
                Err(e) => Err(format!("write {}: {e}", shown(repo_root, &f))),
            }
        };
        check(contain::Stage::BeforeCreate)?;
        contain::sweep_stale_temps(&d, is_write_temp_name, WRITE_TEMP_STALE_SECS);
        let current: Current = match contain::read_file_in(&d, leaf) {
            Ok(b) => String::from_utf8(b)
                .map(Some)
                .map_err(|_| "stream did not contain valid UTF-8".to_string()),
            Err(Step::Missing) => Ok(None),
            Err(why) => Err(format!("it {why}")),
        };
        let bytes = content(&f, current)?;
        #[cfg(unix)]
        let permissions = d
            .symlink_metadata(leaf)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.permissions());
        #[cfg(not(unix))]
        let permissions = None;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|t| t.as_nanos())
            .unwrap_or(0);
        let tmp = write_temp_name(name, std::process::id(), nanos);
        // (the race tests swap the directory for a link at `state-write-create`)
        let published = contain::publish(&contain::Publish {
            dir: &d,
            leaf,
            tmp: OsStr::new(&tmp),
            bytes: &bytes,
            permissions,
            check: &check,
            race: "state-write",
        });
        let failure = match published {
            Ok(()) => return Ok(f),
            Err(failure) => failure,
        };
        let msg = match &failure.error {
            contain::PublishError::Check(why) => why.clone(),
            // the folder was removed under this writer: resolve it again
            contain::PublishError::Create(e) if e.kind() == std::io::ErrorKind::NotFound => {
                last = format!("write {}: {e}", shown(repo_root, &f));
                continue;
            }
            contain::PublishError::Create(e)
            | contain::PublishError::Write(e)
            | contain::PublishError::Rename(e) => format!("write {}: {e}", shown(repo_root, &f)),
        };
        return Err(failure.with_cleanup(msg));
    }
    Err(last)
}

/// (0.2.5 D5) From this age (seconds since its last change) a temporary file of [`write_in`]'s own
/// pattern ([`is_write_temp_name`]) is the debris of a writer killed between its write and its
/// rename: the next write into that directory removes it.
pub const WRITE_TEMP_STALE_SECS: u64 = 24 * 60 * 60;

/// The temporary name [`write_in`] writes `name` under before its rename:
/// `.<name>.c3-<pid>-<nanos>.tmp`.
fn write_temp_name(name: &str, pid: u32, nanos: u128) -> String {
    format!(".{name}.c3-{pid}-{nanos}.tmp")
}

/// (0.2.5 D5) Whether `name` is a temporary name of [`write_in`]'s own pattern
/// ([`write_temp_name`]): a dot, a non-empty file name, `.c3-`, the writer's pid and a time in
/// nanoseconds (ASCII digits both), `.tmp` - nothing else.
fn is_write_temp_name(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let Some(rest) = name.strip_prefix('.').and_then(|r| r.strip_suffix(".tmp")) else {
        return false;
    };
    let Some((file, ids)) = rest.rsplit_once(".c3-") else {
        return false;
    };
    match ids.split_once('-') {
        Some((pid, nanos)) => !file.is_empty() && digits(pid) && digits(nanos),
        None => false,
    }
}

// ------------------------------------------------------------------------------ the collab cache

/// (R7b, F47-2) The legacy cache `<collab_root>/.c3` opened through handles, with its parent's
/// handle. When it lies in the repository: from the repository root's handle one component at a
/// time, none followed; outside it: the collab root opened without following it, then its `.c3`.
/// `Err(Some(p))`: the link at `p` stopped it; `Err(None)`: it is not there (or no directory).
fn open_cache_source(repo_root: &Path, collab_root: &Path) -> Result<(Dir, Dir), Option<PathBuf>> {
    let src = collab_root.join(STATE_DIR);
    let Some(rel) = repo_relative_normal(repo_root, &src) else {
        let parent = match Root::open(collab_root) {
            Ok(r) => r.dir().try_clone().map_err(|_| None)?,
            Err(RootError::Link) => return Err(Some(collab_root.to_path_buf())),
            Err(_) => return Err(None),
        };
        return match contain::open_child(&parent, OsStr::new(STATE_DIR), false) {
            Ok(d) => Ok((parent, d)),
            Err(Step::Link { .. }) => Err(Some(src)),
            Err(_) => Err(None),
        };
    };
    let root = Root::open_anchor(repo_root).map_err(|_| None)?;
    let mut cur = root.dir().try_clone().map_err(|_| None)?;
    let mut cur_path = repo_root.to_path_buf();
    let mut parent = None;
    for part in rel.split('/').filter(|s| !s.is_empty()) {
        cur_path.push(part);
        let next = match contain::open_child(&cur, OsStr::new(part), false) {
            Ok(d) => d,
            Err(Step::Link { .. }) => return Err(Some(cur_path)),
            Err(_) => return Err(None),
        };
        parent = Some(std::mem::replace(&mut cur, next));
    }
    Ok((parent.ok_or(None)?, cur))
}

/// Move a legacy cache `<collab_root>/.c3/` (C3's `anchor`, `snapshot_seq`, `index/`, ...) into
/// `<repo>/.c3/`, entry by entry, when the destination entry does not exist: an existing
/// destination wins and the source entry is left and named in a note. Nothing moves when the
/// collab root IS the repository root (the same folder), when either folder is a link, (S2,
/// F36-3) when the collab directory is reached through a link (any component of it in the
/// repository), or inside a C3 child (the caller's rule). The emptied source folder is removed.
/// Returns the notes.
pub fn migrate_collab_cache(repo_root: &Path, collab_root: &Path) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    let src = collab_root.join(STATE_DIR);
    let dst = path(repo_root);
    if std::fs::symlink_metadata(&src).is_err() || same_dir(&src, &dst) {
        return notes;
    }
    let src_label = shown(repo_root, &src);
    // (R7b, F47-2) through handles: the source and `.c3/` are opened without following them, and
    // each entry is renamed between the two handles
    let (parent, src_dir) = match open_cache_source(repo_root, collab_root) {
        Ok(v) => v,
        Err(Some(link)) => {
            notes.push(format!(
                "{} is {} - the cache under it is not moved into {STATE_DIR}/ (C3 never walks through a link)",
                shown(repo_root, &link),
                link_words(&link)
            ));
            return notes;
        }
        Err(None) => return notes,
    };
    let entries = match contain::list(&src_dir) {
        Ok(v) => v,
        Err(_) => return notes,
    };
    if entries.is_empty() {
        drop(src_dir);
        let _ = parent.remove_dir(STATE_DIR);
        return notes;
    }
    let dst_dir = match Root::open_anchor(repo_root)
        .map_err(|e| format!("the repository root {}", e.words()))
        .and_then(|r| {
            state_folder(repo_root, &r)
                .map(|(d, _)| d)
                .map_err(|why| match why {
                    FolderError::Step(Step::Create(e)) => {
                        format!("could not create {STATE_DIR}/ ({e})")
                    }
                    FolderError::Step(_) => format!("{STATE_DIR} is a link or not a directory"),
                    FolderError::Held(why) => {
                        format!("{STATE_DIR}/ could not be created now ({why})")
                    }
                    FolderError::Child => CHILD_REFUSAL.to_string(),
                })
        }) {
        Ok(d) => d,
        Err(why) => {
            notes.push(format!("{src_label} not moved: {why}"));
            return notes;
        }
    };
    let mut moved: Vec<String> = Vec::new();
    for name in entries {
        let n = name.to_string_lossy().to_string();
        if contain::entry(&dst_dir, &name).ok().flatten().is_some() {
            notes.push(format!(
                "left {src_label}/{n}: {STATE_DIR}/{n} exists already (the destination wins)"
            ));
            continue;
        }
        contain::race_point("state-cache");
        match src_dir.rename(&name, &dst_dir, &name) {
            Ok(()) => moved.push(n),
            Err(e) => notes.push(format!(
                "left {src_label}/{n}: could not move it into {STATE_DIR}/ ({e})"
            )),
        }
    }
    if !moved.is_empty() {
        notes.insert(
            0,
            format!(
                "moved C3's cache {src_label}/{{{}}} into {STATE_DIR}/ (one per repository now)",
                moved.join(", ")
            ),
        );
    }
    drop(src_dir);
    let _ = parent.remove_dir(STATE_DIR);
    notes
}

// ------------------------------------------------------------------------------ private per-user files

/// (0.2.16) Make `dir` a folder only the current account can open, or adopt it when it already is
/// one of this account's: unix mode `0700`; Windows the current user as owner and a protected DACL
/// (nothing inherited from the parent) with ONE entry - the current user, full control, inherited
/// by what is created inside. The parent is created as usual. An existing `dir` that is a link
/// (symlink, junction, any reparse point) or no folder is refused, and so is one of another
/// account (unix: `chmod` refused; Windows: an owner that is neither the current user nor the
/// owner the system gives this process's own plain folders - the Administrators group when it
/// runs elevated; (0.2.17) such a folder becomes the user's own when it is adopted, or is refused
/// when it cannot - never adopted with the DACL alone) - never re-used. Adoption secures the
/// folder entry, not what is already inside it: a caller that cannot vouch for those children
/// asks [`is_private_dir`] first. For files that hold a secret only for the length of a run (the
/// Z.ai key a `zcode` turn reads); the error names the folder, never what goes into it.
pub fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    private::make_dir(dir)
        .map_err(|e| format!("cannot make the private folder {}: {e}", dir.display()))
}

/// (0.2.17, F11-1) What [`create_private_dir`]'s error says when something is at the name already
/// (a caller that words its own refusal looks for it).
pub const PRIVATE_DIR_EXISTS: &str = "it exists already; refusing to use what C3 did not create";

/// (0.2.17, F11-1) Create `dir` as a private folder in ONE step - never adopt one: the CREATE step
/// of [`ensure_private_dir`] alone (unix `mkdir` with mode `0700`, then `chmod 0700` against the
/// umask; Windows `CreateDirectoryW` with the owner-only descriptor - the current user as owner and
/// the protected one-entry DACL from the creating call), so the folder never has a moment in which
/// another account could open it. Anything at the name already - a folder (empty or not, private or
/// not), a file, a link - is an error ([`PRIVATE_DIR_EXISTS`]) and is left as it was. The new
/// folder is read back with [`is_private_dir`]. The parent is created as usual.
pub fn create_private_dir(dir: &Path) -> Result<(), String> {
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    private::create_dir(dir).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!(
                "cannot create the private folder {}: {PRIVATE_DIR_EXISTS}",
                dir.display()
            )
        } else {
            format!("cannot create the private folder {}: {e}", dir.display())
        }
    })?;
    match is_private_dir(dir) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!(
            "{} was created but is not private to this account; refusing to use it",
            dir.display()
        )),
        Err(e) => Err(format!(
            "{} was created but who may open it cannot be read: {e}",
            dir.display()
        )),
    }
}

/// (0.2.17, F05-2 / F06-2) Whether `dir` already is a private folder as [`ensure_private_dir`]
/// makes it - read only, nothing is changed: a real folder (no link) whose owner is the current
/// user and that only the owner can open (Windows: a protected DACL with exactly the user's one
/// full-control entry, inherited by what is created inside; unix: the effective user as owner and
/// no group or other bits). `Ok(false)` for a link or no folder; `Err` when it cannot be read (a
/// missing folder included).
pub fn is_private_dir(dir: &Path) -> std::io::Result<bool> {
    let m = std::fs::symlink_metadata(dir)?;
    if is_link(&m) || !m.is_dir() {
        return Ok(false);
    }
    private::is_private(dir)
}

/// The project this process reviews ([`set_reviewed_project`]).
static REVIEWED: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// A consultation names the project it reviews before anything is probed: no probe of an engine's CLI
/// puts C3's private home into it either ([`engine_home`]).
pub(crate) fn set_reviewed_project(repo_root: &Path) {
    *REVIEWED.lock().unwrap_or_else(|p| p.into_inner()) = Some(repo_root.to_path_buf());
}

/// The private home of a reviewer engine, `<codex home>/c3/<name>`, as an absolute path: the engine's
/// CLI runs in another directory than C3, so a relative `CODEX_HOME` would name another place there.
/// A home inside `project` is refused - the reviewer reads the project, and C3 keeps there what it
/// has not cleaned yet. Nothing is created here.
pub fn engine_home(name: &str, project: Option<&Path>) -> Result<PathBuf, String> {
    let codex_home = crate::providers::get_codex_home();
    if codex_home.trim().is_empty() {
        return Err(format!(
            "no Codex home (CODEX_HOME / ~/.codex) for the engine's {name}"
        ));
    }
    let home = std::path::absolute(&codex_home)
        .map_err(|e| format!("cannot make the Codex home {codex_home} absolute: {e}"))?
        .join("c3")
        .join(name);
    let reviewed = REVIEWED.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let project = project.or(reviewed.as_deref());
    if let Some(p) = project.filter(|p| real_path(&home).starts_with(real_path(p))) {
        return Err(format!(
            "C3's private home {} lies inside the reviewed project {}; set CODEX_HOME to a folder outside it",
            home.display(),
            p.display()
        ));
    }
    Ok(home)
}

/// `p` with the links of its existing part resolved.
fn real_path(p: &Path) -> PathBuf {
    let mut tail = Vec::new();
    let mut at = p;
    loop {
        if let Ok(real) = std::fs::canonicalize(at) {
            return tail.iter().rev().fold(real, |d, n| d.join(n));
        }
        match (at.parent(), at.file_name()) {
            (Some(up), Some(n)) => {
                tail.push(n);
                at = up;
            }
            _ => return p.to_path_buf(),
        }
    }
}

/// (0.2.17, F05-2 / F06-2 / F11-1) An engine's private home (the mimo home and its `data`, the qwen
/// home) is NEVER adopted: a folder there is used when it is private to this account already
/// ([`is_private_dir`]), or C3 creates it in one step, private from the creating call
/// ([`create_private_dir`]) - so it never has a moment in which others could open it. An existing
/// entry that is not a private folder - a folder others can open or of another owner, EMPTY OR NOT,
/// a link, no folder - is refused, and so is a folder that appears while C3 creates it; nothing
/// there is changed or removed. C3 never turns a folder others could open into a private one: what
/// was put into it while it was open (a `config` layer, a link) cannot be vouched for. A private
/// folder is used with what it holds: a folder is private only when this account (or an
/// administrator) made it so, because another account cannot give a folder to this user as owner.
/// The error names the folder and the way out. (Moved here from the mimo engine for the qwen
/// engine; behaviour and wording unchanged.)
pub fn private_or_created(dir: &Path) -> Result<(), String> {
    let refuse = |what: &str| {
        format!(
            "{} {what} - C3 uses only a folder private already or one it creates itself, never makes an existing one private, and cannot vouch for what was put into it while others could open it; remove it, then C3 makes its own (nothing was changed or removed)",
            dir.display()
        )
    };
    match is_private_dir(dir) {
        Ok(true) => Ok(()),
        Ok(false) => Err(refuse(
            "exists and is not a folder private to this account (empty or not)",
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => created_or_private_by_now(dir)
            .map_err(|e| match e {
                Some(other) => other,
                None => refuse("appeared while C3 was creating it"),
            }),
        Err(e) => Err(format!("cannot read who may open {}: {e}", dir.display())),
    }
}

/// (0.2.17, F14-2) The create step of [`private_or_created`], for a folder that was not there a
/// moment ago. When something got there first ([`PRIVATE_DIR_EXISTS`]) the ordinary case is another
/// C3 process of this account creating the same folder at the same moment: its folder is private
/// already - and a private folder is one this account made so -, so it is used like any private
/// one. Everything else that appeared (another account's folder, one others can open, a link, a
/// file) is `Err(None)`, the caller's refusal; `Err(Some(..))` is any other failure of the
/// creation, in its own words.
pub fn created_or_private_by_now(dir: &Path) -> Result<(), Option<String>> {
    match create_private_dir(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.contains(PRIVATE_DIR_EXISTS) => match is_private_dir(dir) {
            Ok(true) => Ok(()),
            _ => Err(None),
        },
        Err(e) => Err(Some(e)),
    }
}

/// (tests) What a refusal must leave as it was: Windows the owner and DACL of `path` (its security
/// descriptor's bytes), unix its owner and mode.
#[cfg(test)]
pub(crate) fn security_snapshot(path: &Path) -> Vec<u8> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION};
        private::security_of(path, OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION)
            .unwrap()
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect()
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(path).unwrap();
        format!("{} {:o}", m.uid(), m.mode()).into_bytes()
    }
}

/// (0.2.16) Create `path` - it must not exist yet (exclusive create, so a link planted at the name
/// is never followed) - readable and writable by the current account alone, and write `bytes`
/// into it. Unix: mode `0600` from the creating call. Windows: the current user as owner and a
/// protected DACL with the current user's entry alone, set by the creating call - so the content is
/// never readable by another account, whatever the folder above grants. A file a write error left
/// is removed again. The error names the file, never its content.
pub fn create_private_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut f =
        private::create_file(path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    if let Err(e) = f.write_all(bytes).and_then(|()| f.flush()) {
        drop(f);
        let _ = std::fs::remove_file(path);
        return Err(format!("cannot write {}: {e}", path.display()));
    }
    Ok(())
}

#[cfg(unix)]
mod private {
    use std::io;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    use std::path::Path;

    /// (0.2.17, F11-1) The CREATE step: a new folder, mode `0700` from the creating call, then
    /// exactly `0700` again (the umask may have cleared bits). `AlreadyExists` when anything is at
    /// the name - nothing is changed then.
    pub(super) fn create_dir(dir: &Path) -> io::Result<()> {
        std::fs::DirBuilder::new().mode(0o700).create(dir)?;
        restrict(dir)
    }

    pub(super) fn make_dir(dir: &Path) -> io::Result<()> {
        match create_dir(dir) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let m = std::fs::symlink_metadata(dir)?;
                if super::is_link(&m) || !m.is_dir() {
                    return Err(io::Error::other(
                        "it exists as a link or as no folder; refusing to use it",
                    ));
                }
            }
            Err(e) => return Err(e),
        }
        // An adopted folder may allow more: `chmod` puts back exactly 0700 - and only the owner
        // may, so another account's folder stops here.
        restrict(dir)
    }

    fn restrict(dir: &Path) -> io::Result<()> {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("cannot restrict it to its owner ({e}); is it another account's?"),
            )
        })
    }

    pub(super) fn create_file(path: &Path) -> io::Result<std::fs::File> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }

    /// The effective user owns `dir` and no group or other bit is set.
    pub(super) fn is_private(dir: &Path) -> io::Result<bool> {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(dir)?;
        Ok(m.uid() == rustix::process::geteuid().as_raw() && m.mode() & 0o077 == 0)
    }
}

/// The Windows half. `windows-sys` is already a dependency; its `Win32_Security` items are compiled
/// in for cap-std's platform layer (declared in the workspace manifest since 0.2.16).
#[cfg(windows)]
mod private {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use std::path::Path;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{
        ERROR_ALREADY_EXISTS, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::{
        AddAccessAllowedAceEx, EqualSid, GetFileSecurityW, GetLengthSid,
        GetSecurityDescriptorOwner, GetTokenInformation, InitializeAcl,
        InitializeSecurityDescriptor, SetFileSecurityW, SetSecurityDescriptorControl,
        SetSecurityDescriptorDacl, SetSecurityDescriptorOwner, TokenOwner, TokenUser,
        ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION,
        OBJECT_INHERIT_ACE, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
        PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SE_DACL_PROTECTED,
        TOKEN_INFORMATION_CLASS, TOKEN_OWNER, TOKEN_USER,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateDirectoryW, CreateFileW, CREATE_NEW, FILE_ALL_ACCESS, FILE_ATTRIBUTE_NORMAL,
    };

    /// `SECURITY_DESCRIPTOR_REVISION` (not in the `windows-sys` features this build enables).
    const SECURITY_DESCRIPTOR_REVISION: u32 = 1;
    /// `GetCurrentProcessToken()`: a header-only pseudo-handle, valid for queries since Windows 8;
    /// nothing to close.
    const CURRENT_PROCESS_TOKEN: HANDLE = -4isize as HANDLE;

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    /// The current user's SID, in the buffer `GetTokenInformation(TokenUser)` filled.
    pub(super) struct UserSid {
        buf: Vec<u64>,
    }

    /// What the process token says for `class`, in a buffer 8-aligned for the pointer the
    /// answer's struct starts with (`TOKEN_USER`, `TOKEN_OWNER`).
    fn token_information(class: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<u64>> {
        let mut need = 0u32;
        // SAFETY: a size query - no buffer, length 0 - on the process token pseudo-handle.
        unsafe { GetTokenInformation(CURRENT_PROCESS_TOKEN, class, null_mut(), 0, &mut need) };
        if need == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buf = vec![0u64; (need as usize).div_ceil(8)];
        // SAFETY: `buf` holds at least `need` bytes, 8-aligned for the pointer in the struct.
        let ok = unsafe {
            GetTokenInformation(
                CURRENT_PROCESS_TOKEN,
                class,
                buf.as_mut_ptr().cast(),
                need,
                &mut need,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(buf)
    }

    impl UserSid {
        pub(super) fn current() -> io::Result<Self> {
            Ok(UserSid {
                buf: token_information(TokenUser)?,
            })
        }

        pub(super) fn psid(&self) -> PSID {
            // SAFETY: `buf` starts with the TOKEN_USER the call above wrote; its SID points into
            // `buf`, which lives as long as `self`.
            unsafe { (*(self.buf.as_ptr() as *const TOKEN_USER)).User.Sid }
        }
    }

    /// An absolute security descriptor: owner the user, a protected DACL with the user's one
    /// full-control entry (`ace_flags`: inheritance for a folder, none for a file). It points
    /// into `_acl` and into the [`UserSid`] it was made from, which must outlive its use.
    struct OwnerOnly {
        sd: SECURITY_DESCRIPTOR,
        _acl: Vec<u32>,
    }

    fn owner_only(user: &UserSid, ace_flags: u32) -> io::Result<OwnerOnly> {
        let sid = user.psid();
        // SAFETY: `sid` is a valid SID kept alive by `user`.
        let sid_len = unsafe { GetLengthSid(sid) } as usize;
        let acl_len = std::mem::size_of::<ACL>() + std::mem::size_of::<ACCESS_ALLOWED_ACE>()
            - std::mem::size_of::<u32>()
            + sid_len;
        let mut acl = vec![0u32; acl_len.div_ceil(4)];
        let pacl = acl.as_mut_ptr() as *mut ACL;
        let mut sd: SECURITY_DESCRIPTOR = Default::default();
        let psd = &mut sd as *mut SECURITY_DESCRIPTOR as PSECURITY_DESCRIPTOR;
        // SAFETY: `acl` is DWORD-aligned and as long as the length given; `sid` is valid; `psd`
        // points at a SECURITY_DESCRIPTOR on this frame. The descriptor stores pointers to the
        // ACL (heap, moved into the result unchanged) and to the SID (owned by `user`).
        let ok = unsafe {
            InitializeAcl(pacl, (acl.len() * 4) as u32, ACL_REVISION) != 0
                && AddAccessAllowedAceEx(pacl, ACL_REVISION, ace_flags, FILE_ALL_ACCESS, sid) != 0
                && InitializeSecurityDescriptor(psd, SECURITY_DESCRIPTOR_REVISION) != 0
                && SetSecurityDescriptorOwner(psd, sid, 0) != 0
                && SetSecurityDescriptorDacl(psd, 1, pacl, 0) != 0
                && SetSecurityDescriptorControl(psd, SE_DACL_PROTECTED, SE_DACL_PROTECTED) != 0
        };
        if !ok {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnerOnly { sd, _acl: acl })
    }

    fn attributes(sec: &mut OwnerOnly) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: &mut sec.sd as *mut SECURITY_DESCRIPTOR as *mut c_void,
            bInheritHandle: 0,
        }
    }

    /// The security descriptor of `path` with the parts `info` asks for (self-relative).
    pub(super) fn security_of(path: &Path, info: u32) -> io::Result<Vec<u64>> {
        let w = wide(path);
        let mut need = 0u32;
        // SAFETY: a size query - no buffer, length 0 - for a NUL-terminated path.
        unsafe { GetFileSecurityW(w.as_ptr(), info, null_mut(), 0, &mut need) };
        if need == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buf = vec![0u64; (need as usize).div_ceil(8)];
        // SAFETY: `buf` holds at least `need` bytes.
        let ok =
            unsafe { GetFileSecurityW(w.as_ptr(), info, buf.as_mut_ptr().cast(), need, &mut need) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(buf)
    }

    /// Whose `path` is, by its owner.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Owner {
        /// The current user.
        User,
        /// Not the user, but the owner the system gives to what this process creates without
        /// naming one (`TokenOwner`): the Administrators group for an elevated administrator.
        ProcessDefault,
        /// Anyone else.
        Other,
    }

    /// (tests) Whether `path` is this account's ([`owner_kind`] is not [`Owner::Other`]).
    #[cfg(test)]
    pub(super) fn owned_by(path: &Path, user: &UserSid) -> io::Result<bool> {
        Ok(owner_kind(path, user)? != Owner::Other)
    }

    /// The owner of `path`, classed. It is this account's when the owner is the current user, or
    /// the owner the system gives to what this process creates without naming one
    /// (`TokenOwner`). The two differ for an elevated administrator, whose plain folders belong
    /// to the Administrators group: a folder made in an elevated shell - or by a test on a CI
    /// runner - is still this account's (it was refused as another account's). Another account
    /// cannot plant such a folder: naming a group as owner takes the membership with the owner
    /// right, or a restore privilege, and whoever holds one of them opens the folder anyway.
    pub(super) fn owner_kind(path: &Path, user: &UserSid) -> io::Result<Owner> {
        let mut sd = security_of(path, OWNER_SECURITY_INFORMATION)?;
        let mut owner: PSID = null_mut();
        let mut defaulted = 0;
        // SAFETY: `sd` is the self-relative descriptor GetFileSecurityW wrote; `owner` points into
        // it and is read while `sd` lives.
        let ok = unsafe {
            GetSecurityDescriptorOwner(sd.as_mut_ptr().cast(), &mut owner, &mut defaulted)
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if owner.is_null() {
            return Ok(Owner::Other);
        }
        // SAFETY: two valid SIDs.
        if unsafe { EqualSid(owner, user.psid()) } != 0 {
            return Ok(Owner::User);
        }
        let default_owner = token_information(TokenOwner)?;
        // SAFETY: `default_owner` starts with the TOKEN_OWNER the call wrote; its SID points into
        // that buffer, which lives to the end of this function.
        let default_sid = unsafe { (*(default_owner.as_ptr() as *const TOKEN_OWNER)).Owner };
        // SAFETY: two valid SIDs.
        if !default_sid.is_null() && unsafe { EqualSid(owner, default_sid) } != 0 {
            return Ok(Owner::ProcessDefault);
        }
        Ok(Owner::Other)
    }

    /// (0.2.17, F11-1) The CREATE step: `CreateDirectoryW` with the owner-only descriptor - the
    /// user as owner (named explicitly, so an elevated process's default owner, the
    /// Administrators group, never applies) and the protected one-entry DACL - from the creating
    /// call. `ERROR_ALREADY_EXISTS` (`AlreadyExists`) when anything is at the name - nothing is
    /// changed then.
    pub(super) fn create_dir(dir: &Path) -> io::Result<()> {
        let user = UserSid::current()?;
        let mut sec = owner_only(&user, OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE)?;
        let sa = attributes(&mut sec);
        let w = wide(dir);
        // SAFETY: a NUL-terminated path and attributes whose descriptor lives in `sec`.
        if unsafe { CreateDirectoryW(w.as_ptr(), &sa) } != 0 {
            return Ok(());
        }
        Err(io::Error::last_os_error())
    }

    pub(super) fn make_dir(dir: &Path) -> io::Result<()> {
        match create_dir(dir) {
            Ok(()) => return Ok(()),
            Err(e) if e.raw_os_error() == Some(ERROR_ALREADY_EXISTS as i32) => {}
            Err(e) => return Err(e),
        }
        let user = UserSid::current()?;
        let mut sec = owner_only(&user, OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE)?;
        let w = wide(dir);
        let m = std::fs::symlink_metadata(dir)?;
        if super::is_link(&m) || !m.is_dir() {
            return Err(io::Error::other(
                "it exists as a link or as no folder; refusing to use it",
            ));
        }
        let owner = owner_kind(dir, &user)?;
        if owner == Owner::Other {
            return Err(io::Error::other(
                "it exists and belongs to another account; refusing to use it",
            ));
        }
        // Ours: put the owner-only DACL back (a folder made by hand may inherit more). (0.2.17,
        // F05-2) A folder of the process's default owner (an elevated administrator's plain
        // folder) BECOMES the user's own: owner and DACL are set in one call, which needs
        // WRITE_OWNER - without it the folder is refused, never adopted with the DACL alone (its
        // old owner could rewrite that DACL). The owner is read back either way.
        let dacl = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
        let info = if owner == Owner::ProcessDefault {
            OWNER_SECURITY_INFORMATION | dacl
        } else {
            dacl
        };
        let psd = &mut sec.sd as *mut SECURITY_DESCRIPTOR as PSECURITY_DESCRIPTOR;
        // SAFETY: as above; the user as owner holds WRITE_DAC.
        if unsafe { SetFileSecurityW(w.as_ptr(), info, psd) } == 0 {
            let e = io::Error::last_os_error();
            if owner == Owner::ProcessDefault {
                return Err(io::Error::new(
                    e.kind(),
                    format!("it belongs to this process's default owner and cannot be made the user's own ({e}); refusing to use it - remove it and run again"),
                ));
            }
            return Err(e);
        }
        if owner_kind(dir, &user)? != Owner::User {
            return Err(io::Error::other(
                "it did not become the user's own; refusing to use it",
            ));
        }
        Ok(())
    }

    /// The current user owns `dir`, and its DACL is protected and holds exactly the user's one
    /// full-control entry, inherited by folders and files inside - the descriptor [`make_dir`]
    /// gives.
    pub(super) fn is_private(dir: &Path) -> io::Result<bool> {
        const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
        let user = UserSid::current()?;
        if owner_kind(dir, &user)? != Owner::User {
            return Ok(false);
        }
        let (protected, aces) = dacl_of(dir)?;
        let inherit = (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE) as u8;
        Ok(protected && aces == [(ACCESS_ALLOWED_ACE_TYPE, true, FILE_ALL_ACCESS, inherit)])
    }

    pub(super) fn create_file(path: &Path) -> io::Result<std::fs::File> {
        let user = UserSid::current()?;
        let mut sec = owner_only(&user, 0)?;
        let sa = attributes(&mut sec);
        let w = wide(path);
        // SAFETY: a NUL-terminated path, attributes whose descriptor lives in `sec`, no template.
        let h = unsafe {
            CreateFileW(
                w.as_ptr(),
                GENERIC_WRITE,
                0,
                &sa,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a valid handle this call opened and nobody else owns.
        Ok(unsafe { std::fs::File::from_raw_handle(h) })
    }

    /// One DACL entry: its type, whether it names the current user, its access mask and its flags.
    pub(super) type AceSummary = (u8, bool, u32, u8);

    /// The DACL of `path`: whether it is protected, and its entries (`Err` for no DACL at all).
    pub(super) fn dacl_of(path: &Path) -> io::Result<(bool, Vec<AceSummary>)> {
        use windows_sys::Win32::Security::{
            GetAce, GetSecurityDescriptorControl, GetSecurityDescriptorDacl, ACE_HEADER,
        };
        let user = UserSid::current()?;
        let mut sd = security_of(path, DACL_SECURITY_INFORMATION)?;
        let psd: PSECURITY_DESCRIPTOR = sd.as_mut_ptr().cast();
        let (mut control, mut revision) = (0u16, 0u32);
        let (mut present, mut defaulted) = (0, 0);
        let mut pacl: *mut ACL = null_mut();
        // SAFETY: `psd` is the descriptor GetFileSecurityW wrote; every pointer read below points
        // into it and is read while `sd` lives.
        unsafe {
            if GetSecurityDescriptorControl(psd, &mut control, &mut revision) == 0
                || GetSecurityDescriptorDacl(psd, &mut present, &mut pacl, &mut defaulted) == 0
            {
                return Err(io::Error::last_os_error());
            }
            if present == 0 || pacl.is_null() {
                return Err(io::Error::other("no DACL: everyone has access"));
            }
            let mut out = Vec::new();
            for i in 0..u32::from((*pacl).AceCount) {
                let mut ace: *mut c_void = null_mut();
                if GetAce(pacl, i, &mut ace) == 0 {
                    return Err(io::Error::last_os_error());
                }
                let header = *(ace as *const ACE_HEADER);
                let allowed = &*(ace as *const ACCESS_ALLOWED_ACE);
                let sid = &allowed.SidStart as *const u32 as PSID;
                let is_user = EqualSid(sid, user.psid()) != 0;
                out.push((header.AceType, is_user, allowed.Mask, header.AceFlags));
            }
            Ok((control & SE_DACL_PROTECTED != 0, out))
        }
    }
}

#[cfg(test)]
mod private_tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p =
            std::env::temp_dir().join(format!("c3-private-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn private_dir_and_file_are_the_current_accounts_alone() {
        let root = scratch("own");
        let dir = root.join("c3").join("zcode-prov");
        ensure_private_dir(&dir).unwrap();
        let file = dir.join("c3-zcode-prov-test.json");
        create_private_file(&file, b"{\"apiKey\":\"dummy-not-a-key\"}").unwrap();
        assert_eq!(
            std::fs::read(&file).unwrap(),
            b"{\"apiKey\":\"dummy-not-a-key\"}"
        );
        // an existing name is never written through: exclusive create
        assert!(create_private_file(&file, b"other").is_err());
        assert_eq!(
            std::fs::read(&file).unwrap(),
            b"{\"apiKey\":\"dummy-not-a-key\"}"
        );
        // adopting the folder again is fine and keeps it private
        ensure_private_dir(&dir).unwrap();
        assert!(is_private_dir(&dir).unwrap());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dmode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            assert_eq!(dmode, 0o700, "folder mode {dmode:o}");
            let fmode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            assert_eq!(fmode & 0o077, 0, "file mode {fmode:o}");
        }
        #[cfg(windows)]
        {
            const ALLOWED: u8 = 0; // ACCESS_ALLOWED_ACE_TYPE
            const FILE_ALL_ACCESS: u32 = 0x001F_01FF;
            let user = private::UserSid::current().unwrap();
            for (path, flags) in [(&dir, 0x3u8), (&file, 0u8)] {
                let (protected, aces) = private::dacl_of(path).unwrap();
                assert!(protected, "{}: the DACL must not inherit", path.display());
                assert_eq!(
                    aces,
                    vec![(ALLOWED, true, FILE_ALL_ACCESS, flags)],
                    "{}: one entry, the current user's",
                    path.display()
                );
                assert!(
                    private::owned_by(path, &user).unwrap(),
                    "{}",
                    path.display()
                );
            }
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    // (0.2.16, the Windows CI runner) A folder this very process made the ordinary way is
    // adopted - also when the process is an elevated administrator, whose plain folders belong
    // to the Administrators group and not to the user (there it was refused as another
    // account's). What a killed run left in it can still be removed.
    #[test]
    fn a_private_dir_made_the_ordinary_way_is_adopted() {
        let root = scratch("plain");
        let dir = root.join("c3").join("zcode-prov");
        std::fs::create_dir_all(&dir).unwrap();
        let left = dir.join("c3-zcode-prov-left.json");
        std::fs::write(&left, "{}").unwrap();
        // (0.2.17) a folder made the ordinary way is not private yet (inherited entries, or the
        // umask's group/other bits) - the read-only query changes nothing
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert!(!is_private_dir(&dir).unwrap());
        assert!(!is_private_dir(&dir).unwrap());
        ensure_private_dir(&dir).unwrap();
        assert!(is_private_dir(&dir).unwrap(), "adopted: private now");
        std::fs::remove_file(&left).unwrap();
        create_private_file(&dir.join("c3-zcode-prov-test.json"), b"{}").unwrap();
        #[cfg(windows)]
        {
            // the user's own after adoption - on an elevated runner it was the group's before
            let user = private::UserSid::current().unwrap();
            assert_eq!(
                private::owner_kind(&dir, &user).unwrap(),
                private::Owner::User
            );
            let (protected, aces) = private::dacl_of(&dir).unwrap();
            assert!(protected, "the adopted folder's DACL must not inherit");
            assert_eq!(aces.len(), 1, "one entry, the current user's");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_private_dir_that_is_a_file_or_a_link_is_refused() {
        let root = scratch("refuse");
        let file = root.join("not-a-folder");
        std::fs::write(&file, "x").unwrap();
        assert!(ensure_private_dir(&file).is_err());
        // (0.2.17) the query: a file is no private folder, a missing one cannot be read
        assert!(!is_private_dir(&file).unwrap());
        assert!(is_private_dir(&root.join("missing")).is_err());
        #[cfg(unix)]
        {
            let real = root.join("real");
            std::fs::create_dir(&real).unwrap();
            let link = root.join("link");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert!(ensure_private_dir(&link).is_err());
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    // (0.2.17, F11-1) `create_private_dir` creates in one step and never adopts: a new folder
    // (parent included) is private from the creating call - on Windows owned by the USER, also in
    // an elevated process (the Windows CI runner), whose default owner is the Administrators group;
    // anything at the name already - an empty folder, a non-empty one, a private one, a file - is
    // an error and stays exactly as it was.
    #[test]
    fn create_private_dir_creates_and_never_adopts() {
        let root = scratch("create");
        let dir = root.join("c3").join("mimo-home");
        create_private_dir(&dir).unwrap();
        assert!(is_private_dir(&dir).unwrap());
        #[cfg(windows)]
        {
            let user = private::UserSid::current().unwrap();
            assert_eq!(
                private::owner_kind(&dir, &user).unwrap(),
                private::Owner::User,
                "the creating call names the user as owner"
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "folder mode {mode:o}");
        }
        let refused = |p: &Path| {
            let why = create_private_dir(p).unwrap_err();
            assert!(why.contains(PRIVATE_DIR_EXISTS), "{why}");
            assert!(why.contains(&p.display().to_string()), "{why}");
        };
        // private already (C3's own): still an error, nothing changed
        let before = security_snapshot(&dir);
        refused(&dir);
        assert_eq!(security_snapshot(&dir), before);
        assert!(is_private_dir(&dir).unwrap());
        // an empty plain folder: not made private
        let empty = root.join("empty");
        std::fs::create_dir(&empty).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&empty, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let before = security_snapshot(&empty);
        refused(&empty);
        assert_eq!(security_snapshot(&empty), before);
        assert!(!is_private_dir(&empty).unwrap());
        assert!(std::fs::read_dir(&empty).unwrap().next().is_none());
        // a non-empty one: content and descriptor as they were
        let full = root.join("full");
        std::fs::create_dir(&full).unwrap();
        std::fs::write(full.join("x"), b"x").unwrap();
        let before = security_snapshot(&full);
        refused(&full);
        assert_eq!(security_snapshot(&full), before);
        assert_eq!(std::fs::read(full.join("x")).unwrap(), b"x");
        // a file at the name
        let file = root.join("file");
        std::fs::write(&file, b"f").unwrap();
        refused(&file);
        assert_eq!(std::fs::read(&file).unwrap(), b"f");
        std::fs::remove_dir_all(&root).unwrap();
    }
}

// ------------------------------------------------------------------------------ ignore files

/// The ignore file that applies in `dir`: [`IGNORE_FILE`] when the directory has one, else
/// [`LEGACY_IGNORE_FILE`] when it has that, else none.
pub fn ignore_file_in(dir: &Path) -> Option<PathBuf> {
    let f = dir.join(IGNORE_FILE);
    if f.is_file() {
        return Some(f);
    }
    let f = dir.join(LEGACY_IGNORE_FILE);
    f.is_file().then_some(f)
}

/// The project's "never put in AI context" lists (gitignore syntax), read per directory from the
/// repository root down - in each directory its [`IGNORE_FILE`], or its [`LEGACY_IGNORE_FILE`] when
/// it has no `.c3ignore` - the deeper file deciding (a `!` line re-includes). One reader for every
/// place that honours them: discovery (packs, snapshots, fetch) and the `--diff` patch.
#[derive(Debug)]
pub struct ContextIgnore {
    root: PathBuf,
    cache: HashMap<PathBuf, Option<ignore::gitignore::Gitignore>>,
}

impl ContextIgnore {
    pub fn new(root: &Path) -> Self {
        ContextIgnore {
            root: root.to_path_buf(),
            cache: HashMap::new(),
        }
    }

    /// Whether the repo-relative POSIX path `rel` (a directory when `is_dir`) is excluded.
    pub fn excluded(&mut self, rel: &str, is_dir: bool) -> bool {
        let parts: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
        if parts.is_empty() {
            return false;
        }
        let mut full = self.root.clone();
        for part in &parts {
            full.push(part);
        }
        let mut dir = self.root.clone();
        let mut hit = false;
        for (i, part) in parts.iter().enumerate() {
            let gi = self.cache.entry(dir.clone()).or_insert_with(|| {
                let f = ignore_file_in(&dir)?;
                let mut b = ignore::gitignore::GitignoreBuilder::new(&dir);
                let _ = b.add(&f);
                b.build().ok()
            });
            if let Some(g) = gi {
                match g.matched_path_or_any_parents(&full, is_dir) {
                    ignore::Match::Ignore(_) => hit = true,
                    ignore::Match::Whitelist(_) => hit = false,
                    ignore::Match::None => {}
                }
            }
            if i + 1 < parts.len() {
                dir.push(part);
            }
        }
        hit
    }
}

#[cfg(test)]
mod tests;

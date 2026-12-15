//! The public event stream of a run, `events.jsonl`, and how C3 knows it for its own (`F27-10`,
//! `F27-11`).
//!
//! A worker writes its output into the run's private storage ([`crate::work::attempt`]); what the
//! run is judged by is read there. `events.jsonl` in the public record directory is a copy C3 makes
//! when the attempt has ended - and it is also the HISTORY the next attempt is appended to and the
//! report is computed from. The file lies where anybody may edit it, so the trusted ledger keeps the
//! SHA-256 of what C3 wrote, and a history that is not exactly that is never used: the attempt ends
//! `artifact_error`.
//!
//! The ledger is written first: it names the old AND the new content while the file is being
//! replaced, and only the new one afterwards. An interruption anywhere leaves a file the ledger
//! knows.

use super::*;

/// What the ledger says instead of a digest while there is no `events.jsonl` yet.
pub(crate) const ABSENT: &str = "<absent>";

const EVENTS_FILE: &str = "events.jsonl";

/// Which run an operation is about.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RunKey<'a> {
    pub(crate) repo_root: &'a Path,
    pub(crate) collab_root: &'a Path,
    pub(crate) task: &'a str,
    pub(crate) run_id: &'a str,
    pub(crate) generation: &'a str,
}

/// The digest of `content` as the ledger writes it.
fn digest_of(content: Option<&[u8]>) -> String {
    content.map_or_else(|| ABSENT.to_string(), c3_core::sha256_hex)
}

/// What the ledger says `events.jsonl` of the run may be; nothing at all for a row of an earlier
/// version (`F30-4`).
fn known_digests(run: &RunKey<'_>) -> Result<Vec<String>, String> {
    let (_, ledger_path) = repo_ledger_paths(run.repo_root)?;
    let ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(run.repo_root, run.collab_root);
    let row = ledger
        .runs
        .iter()
        .find(|r| row_is(r, &cid, run.task, run.run_id, run.generation))
        .ok_or_else(|| {
            format!(
                "trusted run record missing for {}/{} while checking its event stream",
                run.task, run.run_id
            )
        })?;
    Ok(row.events_digests.clone())
}

fn set_digests(run: &RunKey<'_>, digests: Vec<String>) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(run.repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(run.repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(run.repo_root, run.collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| row_is(r, &cid, run.task, run.run_id, run.generation))
        .ok_or_else(|| {
            format!(
                "trusted run record missing for {}/{} while recording its event stream",
                run.task, run.run_id
            )
        })?;
    row.events_digests = digests;
    write_trusted_ledger(&ledger_path, &ledger)
}

/// `events.jsonl` of the run as it is, verified against the ledger; `None`: there is none, and the
/// ledger says so too. `Err`: it is not what C3 wrote - it is left as it is and not used.
pub(crate) fn read_history(run: &RunKey<'_>, rec_root: &Root) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    let content = match contain::open_file_in(rec_root.dir(), OsStr::new(EVENTS_FILE)) {
        Ok(mut f) => {
            let nlink = contain::file_nlink(&f)
                .map_err(|e| format!("could not inspect events.jsonl link count ({e})"))?;
            if nlink != 1 {
                return Err(format!(
                    "refusing hard-linked events.jsonl (nlink={nlink}) as the history of the run"
                ));
            }
            let mut b = Vec::new();
            f.read_to_end(&mut b)
                .map_err(|e| format!("could not read events.jsonl ({e})"))?;
            Some(b)
        }
        Err(contain::Step::Missing) => None,
        Err(e) => return Err(format!("could not open events.jsonl ({e})")),
    };
    let now = digest_of(content.as_deref());
    let known = known_digests(run)?;
    if known.contains(&now) {
        return Ok(content);
    }
    if known.is_empty() {
        return Err("the ledger has no record of the event stream of this run (an earlier version started it), so its history cannot be verified; it is not continued".to_string());
    }
    Err(match (content.is_some(), known.iter().all(|d| d == ABSENT)) {
        (false, _) => "events.jsonl, the history of this run, is gone; nothing is computed without it".to_string(),
        (true, true) => "events.jsonl is there, but the ledger knows of none this run wrote; it is left as it is and not used".to_string(),
        (true, false) => "events.jsonl is not the stream C3 wrote for this run (its SHA-256 is not the one in the ledger); it is left as it is and not used".to_string(),
    })
}

/// Put `bytes` in the place of `basis`, the verified history they begin with (`None`: there was none),
/// and of nothing else (`F30-7`). A file that is not `basis` any more when the new one is staged is an error and
/// stays; one that was saved in the last moment is displaced by the exchange, kept beside the stream
/// and named on stderr - the run is judged by `bytes` either way.
///
/// A file system without these renames (a Windows drive mounted into WSL) gets the new part added to
/// the end of the verified file instead (`F33-2`, [`contain::extend_in_place`]): nothing is replaced
/// there either, and an edit made meanwhile is an error. An interruption in the middle leaves a part of
/// the attempt, which the ledger does not know: such a run is not continued.
fn publish_history(rec_root: &Root, basis: Option<&[u8]>, bytes: &[u8]) -> Result<(), String> {
    let leaf = OsStr::new(EVENTS_FILE);
    let still_basis = |_: contain::Stage| -> Result<(), String> {
        let now = match contain::read_file_in(rec_root.dir(), leaf) {
            Ok(b) => Some(b),
            Err(contain::Step::Missing) => None,
            Err(e) => return Err(format!("events.jsonl {e}")),
        };
        if now.as_deref() == basis {
            return Ok(());
        }
        Err("events.jsonl was changed while the attempt was added to it; it is left as it is and not used".to_string())
    };
    let tmp = format!(".c3-events-{}.tmp", uuid::Uuid::new_v4().simple());
    let staged = contain::Publish {
        dir: rec_root.dir(),
        leaf,
        tmp: OsStr::new(&tmp),
        bytes,
        permissions: None,
        check: &still_basis,
        race: "work-events",
    };
    let expect = if basis.is_some() {
        ExchangeExpect::MustExist
    } else {
        ExchangeExpect::MustNotExist
    };
    let done = contain::publish_exchange_strict(
        &staged,
        basis.unwrap_or(ABSENT_SENTINEL_BASIS),
        None,
        expect,
    );
    let failed = match done {
        Ok(done) => {
            let kept_at = |name: &OsStr| rec_root.path().join(name).display().to_string();
            if let Some(line) = done.notice(EVENTS_FILE, kept_at) {
                eprintln!("{}: {line}", crate::work::TOOL);
            }
            return Ok(());
        }
        Err(f) => f,
    };
    let no_exchange = matches!(&failed.error, contain::PublishError::Rename(e)
        if e.kind() == std::io::ErrorKind::Unsupported);
    if no_exchange && failed.cleanup.is_none() {
        let more = &bytes[basis.map_or(0, <[u8]>::len)..];
        return contain::extend_in_place(rec_root.dir(), leaf, basis, more, staged.race);
    }
    let msg = match &failed.error {
        contain::PublishError::Check(why) => why.clone(),
        contain::PublishError::Create(e)
        | contain::PublishError::Write(e)
        | contain::PublishError::Rename(e) => format!("events.jsonl could not be written ({e})"),
    };
    Err(failed.with_cleanup(msg))
}

/// Add what one attempt wrote to the run's public `events.jsonl`: the first attempt's stream as it
/// is, a later one (`resume_n`) behind a separator line. Returns the whole stream, every byte of it
/// either verified against the ledger or read from the private storage.
pub(crate) fn append_attempt(
    run: &RunKey<'_>,
    rec_root: &Root,
    resume_n: Option<i64>,
    attempt_events: &[u8],
) -> Result<String, String> {
    let history = read_history(run, rec_root)?;
    let before = digest_of(history.as_deref());
    let basis = history.clone();
    let mut combined = history.unwrap_or_default();
    match resume_n {
        None if combined.is_empty() => combined.extend_from_slice(attempt_events),
        None => return Err("the run has an event stream before its first attempt".to_string()),
        Some(n) => {
            if !combined.is_empty() && !combined.ends_with(b"\n") {
                combined.push(b'\n');
            }
            combined.extend_from_slice(
                format!(
                    "{{\"type\":\"c3\",\"subtype\":\"resume\",\"n\":{n},\"at\":\"{}\"}}\n",
                    chrono::Utc::now().to_rfc3339()
                )
                .as_bytes(),
            );
            let end = attempt_events
                .iter()
                .rposition(|b| !matches!(b, b'\n' | b'\r'))
                .map_or(0, |i| i + 1);
            if end > 0 {
                combined.extend_from_slice(&attempt_events[..end]);
                combined.push(b'\n');
            }
        }
    }
    let after = digest_of(Some(&combined));
    set_digests(run, vec![before, after.clone()])?;
    contain::race_point("work-events-before-publish");
    publish_history(rec_root, basis.as_deref(), &combined)?;
    contain::race_point("work-events-published");
    set_digests(run, vec![after])?;
    Ok(String::from_utf8_lossy(&combined).into_owned())
}

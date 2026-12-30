//! The roster of one session (`c3 roster session`, the MCP tool `c3_roster`): only these entries,
//! these and more, these for that role. It lies over the roster file and never changes it.
//!
//! One small file per project checkout and host session under `<codex home>/c3/roster-sessions/`,
//! never in the repository. A host that gives no session id gets a file bound to the project, which
//! every session of the project uses that has none of its own; such a session's first edit copies it
//! into its own file. It ends with the session (another
//! session has another id), 12 hours after the last run that used it, or by `clear`.
//!
//! [`routing_roster`] is the one place a routing path takes the roster from: the entries it leaves
//! out carry [`RosterEntry::session_out`], and `also` lifts `on_request` for the entries it names.
//! Nothing else is lifted: a reserve, an outage and a switched-off plan hold as before. A file that
//! cannot be read refuses the run; it is never taken for "none".

use std::path::{Path, PathBuf};

use c3_core::roster::{Roster, RosterEntry, SessionRole, SessionRoster};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::providers;
use crate::roster_tree::{capped, shown};

/// How long a session's roster lasts without a run that used it.
const IDLE_HOURS: i64 = 12;

/// One named roster entry. The position alone is not enough: the roster may be edited meanwhile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    position: usize,
    provider: String,
    model: String,
    engine: String,
    plan: String,
    /// Named as `#<n>` or `<label> :: <model>`, not by its label alone.
    exact: bool,
}

/// The file. Read strictly: a key this build does not know may be a limit it would not keep.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Overlay {
    version: u32,
    project: String,
    /// `""` for a file bound to the project.
    host: String,
    session: String,
    set_at: String,
    only: Option<Vec<Named>>,
    also: Vec<Named>,
    reviewer: Option<Vec<Named>>,
    advisor: Option<Vec<Named>>,
    worker: Option<Vec<Named>>,
}

impl Overlay {
    fn role(&self, role: SessionRole) -> &Option<Vec<Named>> {
        match role {
            SessionRole::Reviewer => &self.reviewer,
            SessionRole::Advisor => &self.advisor,
            SessionRole::Worker => &self.worker,
        }
    }

    fn role_mut(&mut self, role: SessionRole) -> &mut Option<Vec<Named>> {
        match role {
            SessionRole::Reviewer => &mut self.reviewer,
            SessionRole::Advisor => &mut self.advisor,
            SessionRole::Worker => &mut self.worker,
        }
    }

    fn bound(&self) -> String {
        if self.session.is_empty() {
            "bound to this project, no session id was known".to_string()
        } else {
            format!("this {} session", self.host)
        }
    }
}

/// Where this process looks: the project's folder and the session it belongs to.
struct Place {
    dir: PathBuf,
    project: String,
    session: Option<(String, String)>,
}

impl Place {
    /// `None` without a codex home: nothing can be kept, so nothing is there. `Err`: the project's
    /// folder has no canonical name now, so a file kept under it would not be found again.
    fn here() -> Result<Option<Place>, String> {
        let home = providers::get_codex_home();
        if home.trim().is_empty() {
            return Ok(None);
        }
        let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
        let root = providers::resolve_repo_root(&cwd);
        let root = std::fs::canonicalize(&root)
            .map(providers::dunce_simplify)
            .map_err(|e| {
                format!(
                    "the project's folder {} cannot be resolved ({e}), so no roster of a session can be kept or found for it",
                    root.display()
                )
            })?;
        let mut project = root.to_string_lossy().to_string();
        if cfg!(windows) {
            project = project.to_lowercase();
        }
        let session = c3_core::host::host_session_from(&|k| std::env::var(k).ok())
            .map(|(host, id)| (host.to_string(), id));
        Ok(Some(Place {
            dir: Path::new(&home)
                .join("c3")
                .join("roster-sessions")
                .join(short_hash(&project)),
            project,
            session,
        }))
    }

    fn file(&self, session: Option<&(String, String)>) -> PathBuf {
        self.dir.join(match session {
            Some((host, id)) => format!("s-{}.json", short_hash(&format!("{host}\n{id}"))),
            None => "project.json".to_string(),
        })
    }

    /// This session's own file, then the one bound to the project.
    fn candidates(&self) -> Vec<(PathBuf, Option<&(String, String)>)> {
        let mut out = Vec::new();
        if let Some(s) = &self.session {
            out.push((self.file(Some(s)), Some(s)));
        }
        out.push((self.file(None), None));
        out
    }

    /// What is in force for this process, and what ended by its age.
    fn find(&self, now: DateTime<Utc>) -> Result<Found, String> {
        let mut found = Found::default();
        for (path, session) in self.candidates() {
            let Some((overlay, used)) = read(&path)? else {
                continue;
            };
            let (host, id) = session.cloned().unwrap_or_default();
            if overlay.project != self.project || overlay.host != host || overlay.session != id {
                return Err(unreadable(
                    &path,
                    "it belongs to another project or session",
                ));
            }
            if now - used > Duration::hours(IDLE_HOURS) {
                found.ended.push((path, overlay));
            } else {
                found.live = Some((path, overlay, used));
                break;
            }
        }
        Ok(found)
    }

    /// How many other sessions of this project have a roster of their own that has not ended.
    fn others(&self, now: DateTime<Utc>) -> usize {
        let own = self.session.as_ref().map(|s| self.file(Some(s)));
        let Ok(dir) = std::fs::read_dir(&self.dir) else {
            return 0;
        };
        dir.flatten()
            .map(|e| e.path())
            .filter(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                name.starts_with("s-") && name.ends_with(".json") && Some(p) != own.as_ref()
            })
            .filter(|p| match read(p) {
                Ok(Some((_, used))) => now - used <= Duration::hours(IDLE_HOURS),
                Ok(None) => false,
                Err(_) => true,
            })
            .count()
    }

    /// The one editor at a time: two commands at once must not lose one's names.
    fn lock(&self) -> Result<std::fs::File, String> {
        std::fs::create_dir_all(&self.dir)
            .map_err(|e| format!("could not create {} ({e})", self.dir.display()))?;
        let path = self.dir.join(".lock");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| format!("could not open {} ({e})", path.display()))?;
        let started = std::time::Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(std::fs::TryLockError::WouldBlock) if started.elapsed().as_secs() < 10 => {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(e) => return Err(format!("could not lock {} ({e})", path.display())),
            }
        }
    }
}

#[derive(Default)]
struct Found {
    live: Option<(PathBuf, Overlay, DateTime<Utc>)>,
    ended: Vec<(PathBuf, Overlay)>,
}

fn short_hash(text: &str) -> String {
    c3_core::sha256_hex(text.as_bytes())[..16].to_string()
}

fn unreadable(path: &Path, why: &str) -> String {
    let shared = path.file_name().is_some_and(|n| n == "project.json");
    format!(
        "this session's roster {} cannot be read ({why}), so nobody can be chosen by it; nothing was started - `c3 roster session clear{}` removes it",
        path.display(),
        if shared { " --project" } else { "" }
    )
}

/// Beside the file: when a run last used it. A file of its own, so that a run never writes over an
/// edit made at the same moment.
fn stamp_path(path: &Path) -> PathBuf {
    path.with_extension("used")
}

/// The overlay at `path` and when it was last set or used; `None` when there is none.
fn read(path: &Path) -> Result<Option<(Overlay, DateTime<Utc>)>, String> {
    let text = match c3_core::run_fs::read_bounded_text(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(unreadable(path, &e.to_string())),
    };
    let overlay: Overlay = serde_json::from_str(&text)
        .map_err(|e| unreadable(path, &c3_core::one_line(&e.to_string())))?;
    if overlay.version != 1 {
        return Err(unreadable(path, "another version of c3 wrote it"));
    }
    let time = |t: &str| {
        DateTime::parse_from_rfc3339(t.trim())
            .map(|t| t.with_timezone(&Utc))
            .map_err(|_| unreadable(path, "it has no readable time"))
    };
    let set_at = time(&overlay.set_at)?;
    let used = match c3_core::run_fs::read_bounded_text(stamp_path(path)) {
        Ok(t) => time(&t)?.max(set_at),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => set_at,
        Err(e) => return Err(unreadable(path, &e.to_string())),
    };
    Ok(Some((overlay, used)))
}

fn now() -> Result<DateTime<Utc>, String> {
    providers::get_consult_clock_peek().map(|t| t.with_timezone(&Utc))
}

fn remove(path: &Path) -> Result<bool, String> {
    let _ = std::fs::remove_file(stamp_path(path));
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("could not remove {} ({e})", path.display())),
    }
}

// -------------------------------------------------------------------------------- laid over it

/// The entry a name means in the roster as it is now: the same one at its position, else the only
/// one of that identity. Two of them cannot be told apart, so the name is gone.
fn find<'a>(roster: &'a Roster, n: &Named) -> Option<&'a RosterEntry> {
    let same = |e: &&RosterEntry| {
        e.provider == n.provider && e.model == n.model && e.engine == n.engine && e.plan == n.plan
    };
    let mut hits = roster.entries.iter().filter(same);
    if let Some(e) = hits.clone().find(|e| e.position == n.position) {
        return Some(e);
    }
    let first = hits.next()?;
    hits.next().is_none().then_some(first)
}

fn positions(roster: &Roster, names: &[Named]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for e in names.iter().filter_map(|n| find(roster, n)) {
        if !out.contains(&e.position) {
            out.push(e.position);
        }
    }
    out
}

fn labels(roster: &Roster, at: &[usize]) -> String {
    if at.is_empty() {
        return "nobody".to_string();
    }
    let names: Vec<String> = at
        .iter()
        .filter_map(|p| roster.entries.iter().find(|e| e.position == *p))
        .map(|e| format!("#{} {}", e.position, shown(&e.provider)))
        .collect();
    capped(&names)
}

/// Lay `overlay` over the loaded roster.
fn lay(roster: &mut Roster, overlay: &Overlay) {
    let only = overlay.only.as_ref().map(|n| positions(roster, n));
    let also = positions(roster, &overlay.also);
    let lifted: Vec<Named> = overlay.also.iter().filter(|n| n.exact).cloned().collect();
    let lifted = positions(roster, &lifted);
    let roles = SessionRole::ALL.map(|r| overlay.role(r).as_ref().map(|n| positions(roster, n)));

    let gone = [
        &overlay.only,
        &overlay.reviewer,
        &overlay.advisor,
        &overlay.worker,
    ]
    .into_iter()
    .flatten()
    .flatten()
    .chain(&overlay.also)
    .filter(|n| find(roster, n).is_none())
    .count();
    let mut parts: Vec<String> = Vec::new();
    match (&only, also.is_empty()) {
        (Some(o), true) => parts.push(format!("only {}", labels(roster, o))),
        (Some(o), false) => parts.push(format!(
            "only {} and also {}",
            labels(roster, o),
            labels(roster, &also)
        )),
        (None, false) => parts.push(format!("also {}", labels(roster, &also))),
        (None, true) => {}
    }
    for (role, at) in SessionRole::ALL.iter().zip(&roles) {
        if let Some(at) = at {
            parts.push(format!("{} {}", role.as_str(), labels(roster, at)));
        }
    }
    if gone > 0 {
        parts.push(format!("{gone} name(s) no longer in the roster"));
    }

    let mut limits = [false; 3];
    for role in SessionRole::ALL {
        limits[role as usize] = only.is_some() || roles[role as usize].is_some();
    }
    for e in roster.entries.iter_mut() {
        let p = &e.position;
        let inside = only
            .as_ref()
            .is_none_or(|o| o.contains(p) || also.contains(p));
        for role in SessionRole::ALL {
            let r = role as usize;
            e.session_out[r] = !inside || roles[r].as_ref().is_some_and(|at| !at.contains(p));
        }
        if lifted.contains(p) {
            e.on_request = false;
        }
    }
    let mut record = json!({
        "bound": if overlay.session.is_empty() { "project" } else { "session" },
        "only": only,
        "also": also,
    });
    for (role, at) in SessionRole::ALL.iter().zip(roles) {
        record[role.as_str()] = json!(at);
    }
    roster.session = Some(SessionRoster {
        text: format!("{} ({})", parts.join("; "), overlay.bound()),
        record,
        limits,
    });
}

/// The roster a routing path chooses from: the roster file with this session's roster laid over it,
/// and what the run must say (a roster that ended, or one of another session it does not use).
/// `run`: the call uses it - its 12 hours start again, and what ended is removed.
pub(crate) fn routing_roster(run: bool) -> Result<(Roster, Vec<String>), String> {
    let mut roster = providers::read_reviewer_roster()?;
    let notes = over(&mut roster, run)?;
    Ok((roster, notes))
}

fn over(roster: &mut Roster, run: bool) -> Result<Vec<String>, String> {
    // C3's own maintenance tests a route on a roster of its own; the session is not its business
    if !roster.exists
        || c3_core::spelling::plugin()
        || crate::engines::child_role() == Some(crate::engines::ChildRole::Maintenance)
    {
        return Ok(Vec::new());
    }
    let place = match Place::here() {
        Ok(Some(place)) => place,
        Ok(None) => return Ok(Vec::new()),
        Err(why) => return Ok(vec![format!("{why}; the whole roster is in force")]),
    };
    let now = now()?;
    let found = place.find(now)?;
    let mut notes = Vec::new();
    for (path, overlay) in &found.ended {
        let mut then = roster.clone();
        lay(&mut then, overlay);
        notes.push(format!(
            "this session's roster ended after {IDLE_HOURS} hours without a run that used it and no longer holds: {}",
            then.session.unwrap_or_default().text
        ));
        if run {
            let _lock = place.lock()?;
            // set anew meanwhile: that one stays
            if matches!(read(path), Ok(Some((_, used))) if now - used > Duration::hours(IDLE_HOURS))
            {
                remove(path)?;
            }
        }
    }
    match &found.live {
        Some((path, overlay, used)) => {
            lay(roster, overlay);
            if run {
                let stamp = stamp_path(path);
                if let Err(e) =
                    c3_core::store::write_text_atomic(&stamp, now.to_rfc3339().as_bytes())
                {
                    notes.push(format!(
                        "this run could not be noted as a use of this session's roster ({}: {e}), so it still ends {IDLE_HOURS} hours after {}",
                        stamp.display(),
                        used.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M")
                    ));
                }
            }
        }
        None if place.session.is_none() => notes.extend(other_sessions(place.others(now))),
        None => {}
    }
    Ok(notes)
}

fn other_sessions(n: usize) -> Option<String> {
    (n > 0).then(|| {
        format!("{n} session(s) of this project have a roster of their own (c3 roster session); this call knows no session id and does not use it")
    })
}

/// The roster for a display, with the line about this session's roster; one that cannot be read is
/// said, and the plain roster is shown.
pub(crate) fn for_display(mut roster: Roster) -> (Roster, Option<String>) {
    let line = match over(&mut roster, false) {
        Err(why) => Some(why),
        Ok(notes) => roster
            .session
            .as_ref()
            .map(|s| s.text.clone())
            .or_else(|| (!notes.is_empty()).then(|| notes.join("; "))),
    };
    (roster, line.map(|l| format!("roster session: {l}")))
}

/// The session-start line; `None` when there is nothing to say.
pub fn hook_line() -> Option<String> {
    let roster = providers::read_reviewer_roster().ok()?;
    for_display(roster).1.map(|l| format!("c3: {l}"))
}

/// The warning of a run whose command names a reviewer or worker this session's roster leaves out.
pub(crate) fn named_outside(roster: &Roster, who: &str) -> String {
    format!(
        "{who} is outside this session's roster ({}); it runs because the command names it",
        roster
            .session
            .as_ref()
            .map(|s| s.text.as_str())
            .unwrap_or("")
    )
}

// ------------------------------------------------------------------------------- the commands

/// What `c3 roster session` changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Only,
    Also,
    Role(SessionRole),
}

/// The entries `names` mean, and what to say of them. A label takes all its entries but those that
/// run on request.
fn resolve(
    roster: &Roster,
    names: &[String],
    change: Change,
) -> Result<(Vec<Named>, Vec<String>), String> {
    let mut out: Vec<Named> = Vec::new();
    let mut notes = Vec::new();
    let list = |of: &[&RosterEntry]| {
        of.iter()
            .map(|e| format!("#{}", e.position))
            .collect::<Vec<_>>()
            .join(", ")
    };
    for name in names.iter().flat_map(|n| n.split(',')).map(str::trim) {
        if name.is_empty() {
            continue;
        }
        let (at, why) = c3_core::roster::resolve_reviewer_matcher(&roster.entries, name);
        if !why.is_empty() {
            return Err(shown(&why));
        }
        let hits: Vec<&RosterEntry> = roster
            .active_entries()
            .filter(|e| at.contains(&(e.position as i64)))
            .collect();
        if hits.is_empty() {
            return Err(format!(
                "'{}' is switched off in the roster (ext.c3.inactive); this session's roster cannot switch it on",
                shown(name)
            ));
        }
        let hits: Vec<&RosterEntry> = if change == Change::Role(SessionRole::Worker) {
            let workers: Vec<_> = hits
                .into_iter()
                .filter(|e| crate::work::is_worker_entry(e))
                .collect();
            if workers.is_empty() {
                return Err(format!(
                    "'{}' is no worker (its roster entry lacks the role \"worker\" or a worker engine)",
                    shown(name)
                ));
            }
            workers
        } else {
            hits
        };
        let exact = name.starts_with('#') || name.contains(" :: ");
        let (on_request, plain): (Vec<_>, Vec<_>) = hits.into_iter().partition(|e| e.on_request);
        let taken: Vec<&RosterEntry> = if exact {
            if !on_request.is_empty() && change != Change::Also {
                notes.push(format!(
                    "{} runs on request: `c3 roster session also \"#<n>\"` lets it sit without being named in the command",
                    list(&on_request)
                ));
            }
            plain.into_iter().chain(on_request).collect()
        } else {
            if plain.is_empty() {
                return Err(format!(
                    "'{}' names only entries that run on request; name the one you mean ({})",
                    shown(name),
                    list(&on_request)
                ));
            }
            if !on_request.is_empty() {
                notes.push(format!(
                    "left out, they run on request: {} (`c3 roster session also \"#<n>\"` takes one in)",
                    list(&on_request)
                ));
            }
            plain
        };
        for e in taken {
            match out.iter_mut().find(|n| n.position == e.position) {
                Some(n) => n.exact |= exact,
                None => out.push(Named {
                    position: e.position,
                    provider: e.provider.clone(),
                    model: e.model.clone(),
                    engine: e.engine.clone(),
                    plan: e.plan.clone(),
                    exact,
                }),
            }
        }
    }
    if out.is_empty() {
        return Err("name at least one reviewer (#<n>, a label, \"<label> :: <model>\")".into());
    }
    Ok((out, notes))
}

fn place() -> Result<Place, String> {
    Place::here()?.ok_or_else(|| "no codex home is known, so nothing can be kept".to_string())
}

fn loaded() -> Result<Roster, String> {
    let roster = providers::read_reviewer_roster()?;
    if roster.exists {
        Ok(roster)
    } else {
        Err("there is no roster to choose from".to_string())
    }
}

/// `only`, `also` and `role`: change what is in force (or start it) and say what holds now. A
/// session with an id writes only its own file: what the project's says is copied there at the
/// first edit. `project` edits the shared one.
pub fn set(change: Change, names: &[String], project: bool) -> Result<String, String> {
    let roster = loaded()?;
    let mut place = place()?;
    let own = if project { place.session.take() } else { None };
    let now = now()?;
    let (names, mut notes) = resolve(&roster, names, change)?;
    let _lock = place.lock()?;
    let found = place.find(now)?;
    for (path, _) in &found.ended {
        remove(path)?;
    }
    let (path, mut overlay) = match found.live {
        Some((path, mut overlay, _)) => match &place.session {
            Some((host, id)) if overlay.session.is_empty() => {
                overlay.host = host.clone();
                overlay.session = id.clone();
                notes.push("copied from the roster bound to this project, which stays as it is for the other sessions (`--project` edits that one)".to_string());
                (place.file(place.session.as_ref()), overlay)
            }
            _ => (path, overlay),
        },
        None => {
            let (host, session) = place.session.clone().unwrap_or_default();
            let overlay = Overlay {
                version: 1,
                project: place.project.clone(),
                host,
                session,
                ..Default::default()
            };
            (place.file(place.session.as_ref()), overlay)
        }
    };
    match change {
        Change::Only => {
            overlay.only = Some(names);
            overlay.also = Vec::new();
        }
        Change::Also => {
            let on_request = |n: &Named| find(&roster, n).is_some_and(|e| e.on_request);
            if overlay.only.is_none() && !names.iter().any(on_request) {
                return Err(
                    "nothing to add: without `only` every entry named takes part already (a weighty one on its own purposes)"
                        .to_string(),
                );
            }
            for n in names {
                match overlay.also.iter_mut().find(|a| {
                    find(&roster, a).map(|e| e.position) == find(&roster, &n).map(|e| e.position)
                }) {
                    Some(a) => a.exact |= n.exact,
                    None => overlay.also.push(n),
                }
            }
        }
        Change::Role(role) => {
            if let Some(only) = &overlay.only {
                let inside: Vec<Named> = only.iter().chain(&overlay.also).cloned().collect();
                let inside = positions(&roster, &inside);
                if let Some(n) = names.iter().find(|n| !inside.contains(&n.position)) {
                    return Err(format!(
                        "#{} {} is outside this session's `only` - `c3 roster session also \"#{}\"{}` takes it in first",
                        n.position,
                        shown(&n.provider),
                        n.position,
                        if project { " --project" } else { "" }
                    ));
                }
            }
            *overlay.role_mut(role) = Some(names);
        }
    }
    overlay.set_at = now.to_rfc3339();
    let text = serde_json::to_string_pretty(&overlay).map_err(|e| e.to_string())?;
    c3_core::store::write_text_atomic(&path, text.as_bytes())
        .map_err(|e| format!("could not write {} ({e})", path.display()))?;
    if own.is_some_and(|s| place.file(Some(&s)).is_file()) {
        notes.push("this session has a roster of its own, which holds here instead".to_string());
    }
    let mut said = describe(roster, &overlay, now);
    for n in notes {
        said.push_str(&format!("\nnote: {n}"));
    }
    Ok(said)
}

/// `clear`: this session's own roster ends; without a session id, or with `project`, the one bound
/// to the project, which other sessions may use too. What still holds afterwards is said. A file
/// that cannot be read goes too.
pub fn clear(project: bool) -> Result<String, String> {
    let place = place()?;
    let own = place.session.as_ref().filter(|_| !project);
    let removed = if place.dir.is_dir() {
        let _lock = place.lock()?;
        remove(&place.file(own))?
    } else {
        false
    };
    let what = if own.is_some() {
        "this session's own roster"
    } else {
        "the roster bound to this project"
    };
    let done = if removed {
        format!("{what} is cleared")
    } else {
        format!("{what}: there was none")
    };
    let live = match place.find(now()?) {
        Ok(found) => found.live,
        Err(why) => return Ok(format!("{done}; {why}")),
    };
    let Some((_, overlay, _)) = live else {
        return Ok(format!("{done}; the whole roster is in force"));
    };
    let text = match loaded() {
        Ok(mut roster) => {
            lay(&mut roster, &overlay);
            roster.session.unwrap_or_default().text
        }
        Err(why) => format!("not shown, {why}"),
    };
    Ok(if overlay.session.is_empty() {
        format!("{done}; the one bound to this project still holds here: {text} - `c3 roster session clear --project` ends it for every session of the project")
    } else {
        format!(
            "{done}; this session's own still holds: {text} - `c3 roster session clear` ends it"
        )
    })
}

/// `show`: what holds for this session, or a JSON object.
pub fn show(as_json: bool) -> Result<String, String> {
    let roster = loaded()?;
    let place = place()?;
    let now = now()?;
    let found = place.find(now)?;
    if let Some((path, overlay, used)) = &found.live {
        if !as_json {
            return Ok(describe(roster, overlay, *used));
        }
        let mut laid = roster;
        lay(&mut laid, overlay);
        let mut v = laid.session.clone().unwrap_or_default().record;
        v["in_force"] = json!(true);
        v["text"] = json!(laid.session.as_ref().map(|s| &s.text));
        v["file"] = json!(path);
        v["last_used"] = json!(used.to_rfc3339());
        v["left"] = SessionRole::ALL
            .iter()
            .map(|r| (r.as_str().to_string(), json!(left(&laid, *r))))
            .collect::<serde_json::Map<String, Value>>()
            .into();
        return Ok(v.to_string());
    }
    if as_json {
        return Ok(json!({ "in_force": false }).to_string());
    }
    let mut text = if found.ended.is_empty() {
        "no session roster is in force: the whole roster is".to_string()
    } else {
        format!("this session's roster ended after {IDLE_HOURS} hours without a run that used it; the whole roster is in force")
    };
    if place.session.is_none() {
        if let Some(l) = other_sessions(place.others(now)) {
            text.push_str(&format!("\n{l}"));
        }
    }
    Ok(text)
}

/// The active entries `role` may take without being named in the command.
fn left(laid: &Roster, role: SessionRole) -> Vec<usize> {
    laid.active_entries()
        .filter(|e| !e.session_out[role as usize])
        .filter(|e| match role {
            SessionRole::Worker => crate::work::is_worker_entry(e),
            _ => !e.on_request,
        })
        .map(|e| e.position)
        .collect()
}

fn describe(mut roster: Roster, overlay: &Overlay, used: DateTime<Utc>) -> String {
    lay(&mut roster, overlay);
    let mut lines = vec![format!(
        "roster session: {}",
        roster.session.clone().unwrap_or_default().text
    )];
    for (role, what) in [
        (SessionRole::Reviewer, "review"),
        (SessionRole::Advisor, "advise (framing, decision, stuck)"),
        (SessionRole::Worker, "work"),
    ] {
        let at = left(&roster, role);
        lines.push(if at.is_empty() {
            format!("  {what}: nobody - such a run is refused unless the command names the reviewer (--provider or --model)")
        } else {
            format!("  {what}: {}", labels(&roster, &at))
        });
    }
    let ends = if overlay.session.is_empty() {
        ""
    } else {
        "with the session, "
    };
    lines.push(format!(
        "  ends {ends}{IDLE_HOURS} hours after the last run that used it ({}), or by `c3 roster session clear{}`",
        used.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M"),
        if overlay.session.is_empty() { " --project" } else { "" }
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pipe or an endless file in the place of a session's file is refused at once, not taken for none.
    #[test]
    fn a_session_file_that_is_no_file_is_refused() {
        let dir = std::env::temp_dir().join(format!("c3-session-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("project.json");
        let block = |at: &Path| {
            let _ = std::fs::remove_file(at);
            #[cfg(unix)]
            assert!(std::process::Command::new("mkfifo")
                .arg(at)
                .status()
                .unwrap()
                .success());
            #[cfg(not(unix))]
            std::fs::File::create(at)
                .unwrap()
                .set_len(c3_core::run_fs::MAX_READ + 1)
                .unwrap();
        };
        assert!(read(&path).unwrap().is_none());
        block(&path);
        assert!(read(&path).unwrap_err().contains("cannot be read"));
        std::fs::remove_file(&path).unwrap();
        let overlay = Overlay {
            version: 1,
            set_at: "2026-12-30T12:00:00Z".into(),
            ..Default::default()
        };
        std::fs::write(&path, serde_json::to_string(&overlay).unwrap()).unwrap();
        assert!(read(&path).unwrap().is_some());
        block(&stamp_path(&path));
        assert!(read(&path).unwrap_err().contains("cannot be read"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

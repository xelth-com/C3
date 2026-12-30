//! `c3 arena`: the local rating of the reviewers by the problems the judge proved (stage 1).
//!
//! Reads `sessions.json` and `findings.json` of every task under the collab folder (or one with
//! `--task`), read-only and without a lock. The cases, the duels and the rating are
//! [`c3_core::arena`]; this module reads the files and answers the identity of a model: which
//! player a model is (one model on two plans is one player) and which models a case leaves out
//! (the coordinator's and the judge's, by family as the coordinator-lab rule compares them).
//! Workers have their own arena (`c3 work --arena`).
//!
//! The tasks it read also become the installation's votes for the hub, which reads their files itself
//! ([`crate::telemetry::votes`]); what it has to say of them follows the table.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use c3_core::arena::{self, Case, Duel, Identity, ReplyRecord, Standing};
use c3_core::findings::{Finding, FindingsFile};
use c3_core::ledger::Coordinator;
use c3_core::task_slug;

use crate::panel::plan::{coordinator_in, lab_named_by, model_lab, same_family};
use crate::providers::{resolve_collab_root, resolve_repo_root};

const TOOL: &str = "c3 arena";

/// How many waiting finding ids the summary line names.
const WAITING_SHOWN: usize = 5;

/// Run `c3 arena`; returns the process exit code.
pub fn run(collab_dir: &str, task: &str, json: bool, cases: bool) -> i32 {
    match run_inner(collab_dir, task, json, cases) {
        Ok(code) => code,
        Err(msg) => {
            println!("{TOOL}: {msg}");
            1
        }
    }
}

// ----------------------------------------------------------------------------- identity

/// The player key of a model: [`c3_core::host::model_key`] (case, `[1m]` and one effort word
/// dropped) of its last `/` segment, with `.` and `_` read as `-`, so `deepseek-v4.1-flash` on one
/// plan and `deepseek-v4-1-flash` on another are one player.
pub fn player_key(model: &str) -> String {
    model_key_name(model).replace(['.', '_'], "-")
}

/// How a player is shown: the model id as [`c3_core::host::model_key`] spells it.
fn model_key_name(model: &str) -> String {
    let m = model.trim();
    let last = m.rsplit_once('/').map_or(m, |(_, l)| l);
    c3_core::host::model_key(last)
}

/// The lab of a reply's model: by its id (the vendor table), else by its provider label.
fn reply_lab(provider: &str, model: &str) -> String {
    let lab = model_lab(model);
    if !lab.is_empty() {
        return lab;
    }
    let lab = lab_named_by(provider);
    if !lab.is_empty() {
        return lab;
    }
    lab_named_by(provider.split(['-', '_', '.']).next().unwrap_or(""))
}

/// Whether `member` (of `member_lab`) is `own`'s model by family: the same player, or of the same
/// lab (`own_lab`) and of the same family on its ladder. A lab without a ladder, or a family not
/// known, keeps the whole lab out, as the coordinator-lab rule does.
fn same_player_family(own: &str, own_lab: &str, member: &str, member_lab: &str) -> bool {
    if !own.trim().is_empty() && player_key(own) == player_key(member) {
        return true;
    }
    if own_lab.is_empty() || own_lab != member_lab {
        return false;
    }
    same_family(own_lab, own, member).unwrap_or(true)
}

/// The identity this machine answers: no roster is read, so the same records give the same
/// cases everywhere.
pub struct LocalIdentity;

impl Identity for LocalIdentity {
    fn player(&self, _provider: &str, model: &str) -> (String, String) {
        (player_key(model), model_key_name(model))
    }

    fn left_out(
        &self,
        provider: &str,
        model: &str,
        coordinators: &[Coordinator],
        judges: &[String],
    ) -> bool {
        let lab = reply_lab(provider, model);
        let by_coordinator = coordinators.iter().any(|c| {
            let cl = coordinator_in(c, &[]);
            match cl.model.as_deref() {
                Some(own) => same_player_family(own, &cl.lab, model, &lab),
                // the coordinator's model is not known: every model of its lab
                None => !cl.lab.is_empty() && cl.lab == lab,
            }
        });
        by_coordinator
            || judges
                .iter()
                .any(|j| same_player_family(j, &model_lab(j), model, &lab))
    }
}

// ----------------------------------------------------------------------------- reading

/// The cases of every task read, the waiting findings and the notes on files left out.
#[derive(Debug, Default)]
pub struct Records {
    pub cases: Vec<Case>,
    /// `(task, canonical finding id)`, sorted.
    pub waiting: Vec<(String, String)>,
    /// Older cases left out: none of their findings was created by a consultation that writes
    /// `by_model`.
    pub older: usize,
    pub notes: Vec<String>,
    /// The task folders as read.
    pub tasks: Vec<TaskRecords>,
}

/// One task folder as read: its name, its ledger entries as written and its findings.
#[derive(Debug, Default, Clone)]
pub struct TaskRecords {
    pub name: String,
    pub consults: Vec<Value>,
    pub findings: Vec<Finding>,
}

/// A file of a task folder: `Ok(None)` when it is not there; one that cannot be read or does not
/// parse is `Err`, said in `notes` - never taken for a missing or an empty one.
fn read_json(path: &Path, notes: &mut Vec<String>) -> Result<Option<Value>, ()> {
    let mut left_out = |what: &str, e: String| {
        notes.push(format!(
            "left out: {} {what} ({})",
            path.display(),
            c3_core::one_line(&e)
        ));
    };
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            left_out("cannot be read", e.to_string());
            return Err(());
        }
    };
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    match serde_json::from_slice::<Value>(bytes) {
        Ok(v) => Ok(Some(v)),
        Err(e) => {
            left_out("does not parse", e.to_string());
            Err(())
        }
    }
}

/// Read the task folders under `collab_root` (`task` empty: every one): those with a ledger whose
/// findings (if any) read. What is left out is said in `notes`.
pub fn read_tasks(
    collab_root: &Path,
    task: &str,
    notes: &mut Vec<String>,
) -> Result<Vec<TaskRecords>, String> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if !task.is_empty() {
        let one = collab_root.join(task);
        if !one.is_dir() {
            return Err(format!("no task '{task}' under {}.", collab_root.display()));
        }
        dirs.push(one);
    } else if collab_root.is_dir() {
        dirs = std::fs::read_dir(collab_root)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect()
            })
            .unwrap_or_default();
        dirs.sort();
    }
    let mut out = Vec::new();
    for dir in &dirs {
        let name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let Ok(Some(ledger)) = read_json(&dir.join("sessions.json"), notes) else {
            continue;
        };
        let consults: Vec<Value> = match ledger.get("codex").and_then(|c| c.get("consults")) {
            Some(Value::Array(a)) => a.clone(),
            _ => continue,
        };
        let findings = match read_json(&dir.join("findings.json"), notes) {
            Err(()) => continue,
            Ok(Some(v)) => match serde_json::from_value::<FindingsFile>(v) {
                Ok(f) => f.findings,
                Err(e) => {
                    notes.push(format!(
                        "left out: {} does not read as findings ({})",
                        dir.join("findings.json").display(),
                        c3_core::one_line(&e.to_string())
                    ));
                    continue;
                }
            },
            Ok(None) => Vec::new(),
        };
        out.push(TaskRecords {
            name,
            consults,
            findings,
        });
    }
    Ok(out)
}

/// Read the cases of the task folders under `collab_root` (`task` empty: every one).
pub fn read_records(collab_root: &Path, task: &str) -> Result<Records, String> {
    let mut notes = Vec::new();
    let tasks = read_tasks(collab_root, task, &mut notes)?;
    let mut out = Records {
        notes,
        tasks,
        ..Default::default()
    };
    for t in &out.tasks {
        let replies: Vec<ReplyRecord> = t.consults.iter().map(ReplyRecord::from_value).collect();
        // links that builds before 0.2.24 stored without an event (ruling R38; this table only)
        let findings: Vec<_> = t
            .findings
            .iter()
            .cloned()
            .map(c3_core::findings::Finding::with_unrecorded_link)
            .collect();
        let tc = arena::task_cases(&t.name, &replies, &findings, &LocalIdentity);
        out.cases.extend(tc.cases);
        out.older += tc.older;
        out.waiting
            .extend(tc.waiting.into_iter().map(|id| (t.name.clone(), id)));
    }
    // one name per player across tasks
    arena::unify_names(&mut out.cases);
    Ok(out)
}

// ----------------------------------------------------------------------------- output

/// One case as `--json` and `--cases` show it.
#[derive(Debug, Serialize)]
struct CaseOut<'a> {
    task: &'a str,
    purpose: &'a str,
    replies: &'a [i64],
    players: &'a [arena::CasePlayer],
    left_out: &'a [String],
    duels: Vec<Duel>,
}

#[derive(Debug, Serialize)]
struct WaitingOut<'a> {
    task: &'a str,
    id: &'a str,
}

#[derive(Debug, Serialize)]
struct JsonOut<'a> {
    models: &'a [Standing],
    cases_counted: usize,
    cases_silent: usize,
    /// Older cases left out (only when there are any).
    #[serde(skip_serializing_if = "is_zero")]
    cases_older: usize,
    waiting: Vec<WaitingOut<'a>>,
    cases: Vec<CaseOut<'a>>,
    notes: &'a [String],
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Print to the standard output. A reader that has gone (`c3 arena | head`) is no error: the command
/// goes on, so that the votes' stage after the output still runs, and ends with 0.
fn say(text: std::fmt::Arguments<'_>) {
    use std::io::Write;
    let _ = std::io::stdout().lock().write_fmt(text);
}

fn run_inner(collab_dir: &str, task: &str, json: bool, show_cases: bool) -> Result<i32, String> {
    let votes = crate::telemetry::votes::Run::read(None);
    let (collab_root, tasks) = show(collab_dir, task, json, show_cases)?;
    // after the command's own output: what was read becomes votes, and what is due goes out. It never
    // fails this command; with --json its lines stay off the standard output
    let said = votes.end(&collab_root, &tasks).or_else(|| {
        let home = crate::telemetry::votes::home();
        crate::telemetry::votes::key_trouble(&home, &crate::telemetry::hub().base)
    });
    match said {
        Some(l) if json => eprintln!("{l}"),
        Some(l) => say(format_args!("{l}\n")),
        None => {}
    }
    Ok(0)
}

/// Read the records and print them; the folder read and the tasks in it.
fn show(
    collab_dir: &str,
    task: &str,
    json: bool,
    show_cases: bool,
) -> Result<(PathBuf, Vec<String>), String> {
    if !task.is_empty() && !task_slug::is_slug(task) {
        return Err("--task must be a slug (letters, digits, dot, dash, underscore).".to_string());
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let repo_root = resolve_repo_root(&cwd);
    let collab_root = resolve_collab_root(&repo_root, collab_dir);
    let records = read_records(&collab_root, task)?;
    let read: Vec<String> = records.tasks.iter().map(|t| t.name.clone()).collect();
    let table = arena::standings(&records.cases, arena::SEED);
    let duels: Vec<Vec<Duel>> = records.cases.iter().map(arena::case_duels).collect();
    let counted = duels.iter().filter(|d| !d.is_empty()).count();
    let silent = duels.len() - counted;

    if json {
        let out = JsonOut {
            models: &table,
            cases_counted: counted,
            cases_silent: silent,
            cases_older: records.older,
            waiting: records
                .waiting
                .iter()
                .map(|(t, id)| WaitingOut { task: t, id })
                .collect(),
            cases: records
                .cases
                .iter()
                .zip(duels)
                .map(|(c, d)| CaseOut {
                    task: &c.task,
                    purpose: &c.purpose,
                    replies: &c.replies,
                    players: &c.players,
                    left_out: &c.left_out,
                    duels: d,
                })
                .collect(),
            notes: &records.notes,
        };
        let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
        say(format_args!("{text}\n"));
        return Ok((collab_root, read));
    }

    for n in &records.notes {
        say(format_args!("{TOOL}: {n}\n"));
    }
    if table.is_empty() {
        say(format_args!("{TOOL}: no model has a counted case yet.\n"));
    } else {
        say(format_args!("{}", format_table(&table)));
    }
    let summary = summary_line(counted, silent, &records.waiting);
    say(format_args!("{summary}\n"));
    if let Some(line) = older_line(records.older) {
        say(format_args!("{line}\n"));
    }
    if show_cases {
        for (c, d) in records.cases.iter().zip(&duels) {
            say(format_args!("{}\n", case_line(c, d)));
        }
    }
    Ok((collab_root, read))
}

/// The table: model, rating, range, cases, found alone, missed, shared, refuted, provisional.
pub fn format_table(table: &[Standing]) -> String {
    let width = table
        .iter()
        .map(|s| s.model.chars().count())
        .max()
        .unwrap_or(0)
        .max(5);
    let mut out = format!(
        "{:<width$}  {:>6}  {:>9}  {:>5}  {:>5}  {:>6}  {:>6}  {:>7}\n",
        "MODEL", "RATING", "RANGE", "CASES", "ALONE", "MISSED", "SHARED", "REFUTED"
    );
    for s in table {
        let range = format!("{}-{}", s.low, s.high);
        let mut line = format!(
            "{:<width$}  {:>6}  {:>9}  {:>5}  {:>5}  {:>6}  {:>6}  {:>7}",
            s.model, s.rating, range, s.cases, s.found_alone, s.missed, s.shared, s.refuted
        );
        if s.provisional {
            line += "  provisional";
        }
        out += &line;
        out.push('\n');
    }
    out
}

/// The one line under the table: cases counted, cases that say nothing, findings that wait for
/// the judge (the first few ids and the command).
pub fn summary_line(counted: usize, silent: usize, waiting: &[(String, String)]) -> String {
    let mut line = format!(
        "cases counted: {counted}; cases that say nothing: {silent}; findings that wait for the judge: {}",
        waiting.len()
    );
    if waiting.is_empty() {
        return line;
    }
    let one_task = waiting.iter().all(|(t, _)| *t == waiting[0].0);
    let ids: Vec<String> = waiting
        .iter()
        .take(WAITING_SHOWN)
        .map(|(t, id)| {
            if one_task {
                id.clone()
            } else {
                format!("{t}/{id}")
            }
        })
        .collect();
    let more = if waiting.len() > WAITING_SHOWN {
        ", ..."
    } else {
        ""
    };
    let task = if one_task {
        waiting[0].0.as_str()
    } else {
        "<task>"
    };
    line += &format!(
        " ({}{more}); judge one: c3 findings --task {task} --id <id> --severity blocker|major|minor|note --evidence \"<what was run>\"",
        ids.join(", ")
    );
    line
}

/// The line on older cases, only when there are any.
pub fn older_line(older: usize) -> Option<String> {
    (older > 0).then(|| {
        format!(
            "older cases left out: {older} (recorded before C3 wrote by_model; they never count)"
        )
    })
}

/// One line per case: task, purpose, the reply numbers, who named what, the duels.
pub fn case_line(c: &Case, duels: &[Duel]) -> String {
    let replies: Vec<String> = c.replies.iter().map(|n| format!("#{n}")).collect();
    let players: Vec<String> = c
        .players
        .iter()
        .map(|p| {
            let mut s = format!("{} (#{})", p.model, p.n);
            if !p.proven.is_empty() {
                s += &format!(
                    " proven {}",
                    p.proven.iter().cloned().collect::<Vec<_>>().join(" ")
                );
            }
            if !p.refuted.is_empty() {
                s += &format!(
                    " refuted {}",
                    p.refuted.iter().cloned().collect::<Vec<_>>().join(" ")
                );
            }
            if !p.named_lower.is_empty() {
                s += &format!(
                    " named lower {}",
                    p.named_lower.iter().cloned().collect::<Vec<_>>().join(" ")
                );
            }
            s
        })
        .collect();
    let mut line = format!(
        "case {} {} {}: {}",
        c.task,
        if c.purpose.is_empty() {
            "(no purpose)"
        } else {
            &c.purpose
        },
        replies.join(","),
        players.join("; ")
    );
    if !c.left_out.is_empty() {
        line += &format!("; left out: {}", c.left_out.join(", "));
    }
    if duels.is_empty() {
        line += "; says nothing";
    } else {
        let ds: Vec<String> = duels
            .iter()
            .map(|d| {
                if d.counts.a + d.counts.b == 0 {
                    format!("{} draw {}", d.a, d.b)
                } else {
                    let a = (d.score_a * 100.0).round() as i64;
                    format!("{} {a}:{} {}", d.a, 100 - a, d.b)
                }
            })
            .collect();
        line += &format!("; duels: {}", ds.join(", "));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use c3_core::findings::{Finding, FindingStatus, Judged};
    use serde_json::json;

    /// A finding created by a consultation that writes `by_model`.
    fn finding(id: &str, severity: &str) -> Finding {
        serde_json::from_value(json!({
            "id": id, "status": "proposed", "severity": severity,
            "history": [{"when": "t", "status": "proposed", "by": "codex-consult", "by_model": "m"}]
        }))
        .unwrap()
    }

    fn judge(f: &mut Finding, severity: &str) {
        f.judge_severity(
            Judged {
                severity: severity.into(),
                evidence: "ran it".into(),
                when: "t".into(),
                by_model: "claude-fable-5-2".into(),
                ..Default::default()
            },
            "",
            "coordinator",
        );
    }

    fn coordinator(model: Option<&str>) -> Coordinator {
        Coordinator {
            provider: Some("anthropic".into()),
            model: model.map(str::to_string),
            host: "claude-code".into(),
            source: if model.is_some() {
                "host-model".into()
            } else {
                "inferred".into()
            },
            ..Default::default()
        }
    }

    fn reply(n: i64, provider: &str, model: &str, ids: &[&str], c: &Coordinator) -> ReplyRecord {
        ReplyRecord {
            n,
            purpose: "acceptance".into(),
            provider: provider.into(),
            model: model.into(),
            brief_sha256: "b".into(),
            tree_sha256: "t".into(),
            base_commit: "c".into(),
            structured: true,
            verdict: "HOLD".into(),
            finding_ids: ids.iter().map(|s| s.to_string()).collect(),
            coordinator: Some(c.clone()),
            ..Default::default()
        }
    }

    fn names(c: &Case) -> Vec<&str> {
        c.players.iter().map(|p| p.model.as_str()).collect()
    }

    #[test]
    fn one_model_on_two_plans_is_one_player() {
        assert_eq!(
            player_key("deepseek-v4.1-flash-1017"),
            player_key("deepseek-v4-1-flash-1017")
        );
        assert_eq!(
            player_key("claude-opus-5-5-high"),
            player_key("claude-opus-5-5")
        );
        assert_eq!(player_key("GLM-5.4"), player_key("glm-5.4"));
        assert_eq!(player_key("kimi-code/k3.1-pro"), player_key("k3.1-pro"));
        assert_ne!(player_key("gpt-6.2-sol"), player_key("gpt-6.3-astra"));

        let c = coordinator(Some("claude-fable-5-2"));
        let mut fs = vec![finding("F02-1", "major"), finding("F04-1", "note")];
        judge(&mut fs[0], "major");
        let replies = [
            reply(1, "zai", "GLM-5.4", &["F02-1"], &c),
            reply(2, "ZAI-claude", "glm-5.4", &[], &c),
            reply(3, "openai", "gpt-6.3-astra", &["F04-1"], &c),
        ];
        let t = arena::task_cases("t", &replies, &fs, &LocalIdentity);
        assert_eq!(names(&t.cases[0]), ["glm-5.4", "gpt-6.3-astra"]);
        // its first reply counts
        assert_eq!(t.cases[0].players[0].n, 1);
        assert_eq!(arena::case_duels(&t.cases[0])[0].score_a, 1.0);
    }

    #[test]
    fn the_coordinators_family_is_not_a_player() {
        let c = coordinator(Some("claude-opus-5-5"));
        let fs = vec![finding("F02-1", "major")];
        let replies = [
            reply(1, "anthropic-agy", "claude-opus-5-5-high", &[], &c),
            reply(2, "anthropic", "claude-sonnet-5-5", &[], &c),
            reply(3, "openai", "gpt-6.3-astra", &["F02-1"], &c),
        ];
        let t = arena::task_cases("t", &replies, &fs, &LocalIdentity);
        assert_eq!(names(&t.cases[0]), ["claude-sonnet-5-5", "gpt-6.3-astra"]);
        assert_eq!(t.cases[0].left_out, ["claude-opus-5-5"]);

        // another version of the coordinator's family is the coordinator's model too
        let c = coordinator(Some("claude-opus-4-7"));
        let replies = [
            reply(1, "anthropic-agy", "claude-opus-5-5-high", &[], &c),
            reply(3, "openai", "gpt-6.3-astra", &["F02-1"], &c),
            reply(4, "grok", "grok-4.7", &[], &c),
        ];
        let t = arena::task_cases("t", &replies, &fs, &LocalIdentity);
        assert_eq!(names(&t.cases[0]), ["gpt-6.3-astra", "grok-4.7"]);
    }

    #[test]
    fn an_unknown_coordinator_keeps_its_whole_lab_out() {
        let c = coordinator(None);
        let fs = vec![finding("F02-1", "major")];
        let replies = [
            reply(1, "anthropic", "claude-sonnet-5-5", &[], &c),
            reply(2, "anthropic-agy", "claude-opus-5-5-high", &[], &c),
            reply(3, "openai", "gpt-6.3-astra", &["F02-1"], &c),
            reply(4, "gemini", "gemini-4-neon-high", &[], &c),
        ];
        let t = arena::task_cases("t", &replies, &fs, &LocalIdentity);
        assert_eq!(names(&t.cases[0]), ["gemini-4-neon", "gpt-6.3-astra"]);
        assert_eq!(
            t.cases[0].left_out,
            ["claude-opus-5-5", "claude-sonnet-5-5"]
        );
    }

    #[test]
    fn the_judges_model_is_not_a_player() {
        let c = coordinator(Some("claude-fable-5-2"));
        let mut fs = vec![finding("F02-1", "major"), finding("F03-1", "note")];
        fs[0].judge_severity(
            Judged {
                severity: "major".into(),
                evidence: "ran it".into(),
                by_model: "gpt-6.3-astra".into(),
                ..Default::default()
            },
            "",
            "coordinator",
        );
        let replies = [
            reply(1, "grok", "grok-4.7", &["F02-1"], &c),
            reply(2, "openai", "gpt-6.3-astra", &["F03-1"], &c),
            reply(3, "gemini", "gemini-4-neon-high", &[], &c),
        ];
        let t = arena::task_cases("t", &replies, &fs, &LocalIdentity);
        assert_eq!(names(&t.cases[0]), ["gemini-4-neon", "grok-4.7"]);
    }

    #[test]
    fn old_records_make_no_counted_case() {
        let c = coordinator(Some("claude-fable-5-2"));
        let mut fs: Vec<Finding> = ["F02-1", "F03-1"]
            .iter()
            .zip(["blocker", "major"])
            .map(|(id, sev)| {
                serde_json::from_value(json!({"id": id, "status": "proposed", "severity": sev}))
                    .unwrap()
            })
            .collect();
        fs[0]
            .set_status(FindingStatus::Verified, "", "ran it", "t", "coordinator")
            .unwrap();
        fs[1]
            .set_status(FindingStatus::Rejected, "no", "ran it", "t", "coordinator")
            .unwrap();
        let replies = [
            reply(1, "grok", "grok-4.7", &["F02-1"], &c),
            reply(2, "openai", "gpt-6.3-astra", &["F03-1"], &c),
        ];
        let t = arena::task_cases("t", &replies, &fs, &LocalIdentity);
        assert!(t.cases.is_empty());
        assert_eq!(t.older, 1);
        assert_eq!(
            older_line(t.older).unwrap(),
            "older cases left out: 1 (recorded before C3 wrote by_model; they never count)"
        );
        assert!(older_line(0).is_none());
    }

    #[test]
    fn the_lines() {
        let s = summary_line(1, 2, &[]);
        assert_eq!(
            s,
            "cases counted: 1; cases that say nothing: 2; findings that wait for the judge: 0"
        );
        let w = vec![("t".to_string(), "F02-1".to_string())];
        assert!(summary_line(0, 1, &w).ends_with(
            "(F02-1); judge one: c3 findings --task t --id <id> --severity blocker|major|minor|note --evidence \"<what was run>\""
        ));
        let w = vec![
            ("a".to_string(), "F02-1".to_string()),
            ("b".to_string(), "F03-1".to_string()),
        ];
        assert!(summary_line(0, 1, &w)
            .contains("(a/F02-1, b/F03-1); judge one: c3 findings --task <task>"));
    }
}

//! The client's own vectors (`crates/c3-votes-client/vectors/`, written by a generator whose author
//! does not read this crate): `keyfile.json` against the key-file bytes (section 4, R31) and
//! `rows.json` against the rows (section 5, section 7's table, R12-R15, R26-R33). Labels (`k1`,
//! `k2`, `v9`, message and token labels) stand for keys, voters and names this test makes.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use c3_votes::{
    classify, AnswerClass, CaseId, CaseMessage, Limits, Name, Outcome, RequestKind, Token,
};
use c3_votes_client::rows::*;
use c3_votes_client::words::Key;
use common::{corpus, s, seed, unhex};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const INTAKE: &str = "https://intake.example/c3";
const ELSEWHERE: &str = "https://elsewhere.example/c3";

/// Runs every vector through `check` and fails with the list of those that disagree.
fn each(vectors: &[Value], check: impl Fn(&Value) -> Result<(), String>) {
    let mut failures = Vec::new();
    for v in vectors {
        if let Err(why) = check(v) {
            failures.push(format!("{}: {why}", s(v, "name")));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} vectors disagree:\n{}",
        failures.len(),
        vectors.len(),
        failures.join("\n")
    );
}

fn same(got: Value, want: &Value) -> Result<(), String> {
    if &got == want {
        Ok(())
    } else {
        Err(format!("got {got}, want {want}"))
    }
}

// ------------------------------------------------------------------------------- keyfile.json

#[test]
fn keyfile_vectors() {
    let k = corpus(include_str!("../vectors/keyfile.json"));
    let vectors = k["vectors"].as_array().unwrap();
    each(vectors, |v| {
        let input = &v["input"];
        let e = &v["expect"];
        match s(v, "group") {
            "write" => {
                let got = encode_key_file(&seed(s(input, "seed")), s(input, "intake"))
                    .map(|b| c3_votes::hex::encode(&b));
                same(json!(got), &e["hex"])
            }
            "read" => {
                let got = match decode_key_file(&unhex(s(input, "hex"))) {
                    Some(kf) => json!({"Key": {
                        "seed": c3_votes::hex::encode(&kf.seed),
                        "intake": kf.intake,
                    }}),
                    None => json!("NoKey"),
                };
                same(got, e)
            }
            g => Err(format!("group {g}")),
        }
    });
}

// ---------------------------------------------------------------------------------- rows.json

fn seed_of(label: &str) -> [u8; 32] {
    match label {
        "k1" => common::seed_a(),
        "k2" => common::seed_b(),
        "v9" => [9; 32],
        "new" => [0x4e; 32],
        other => panic!("key label {other}"),
    }
}

fn voter_hex(label: &str) -> String {
    Key::from_seed(seed_of(label)).voter().to_hex()
}

fn kref(label: &str, intake: &str) -> KeyRef {
    KeyRef {
        voter: Key::from_seed(seed_of(label)).voter(),
        intake: intake.into(),
    }
}

/// The label of a key: by its voter id.
fn label(k: &KeyRef) -> &'static str {
    ["k1", "k2", "v9", "new"]
        .into_iter()
        .find(|l| Key::from_seed(seed_of(l)).voter() == k.voter)
        .expect("a labelled key")
}

fn label_of_voter(hex: &str) -> String {
    ["k1", "k2", "v9"]
        .into_iter()
        .find(|l| voter_hex(l) == hex)
        .map_or_else(|| hex.to_string(), str::to_string)
}

fn file_read(v: &Value) -> FileRead {
    match v {
        Value::Null => FileRead::Absent,
        Value::String(x) if x == "no-key" => FileRead::Bytes(b"no key here\n".to_vec()),
        Value::String(x) if x == "unreadable" => FileRead::Unreadable,
        Value::String(l) => FileRead::Bytes(encode_key_file(&seed_of(l), INTAKE).unwrap()),
        other => panic!("file {other}"),
    }
}

fn read_files(input: &Value) -> KeyView {
    key_view(
        input["lock"].as_bool().unwrap(),
        &file_read(&input["arena.key.retiring"]),
        &file_read(&input["arena.key"]),
    )
}

/// A `key_view` result as the vectors write it, with keys of `intake`.
fn view_in(v: &Value, intake: &str) -> KeyView {
    match v {
        Value::String(x) if x == "None" => KeyView::None,
        Value::String(x) if x == "Failed" => KeyView::Failed,
        Value::Object(o) => {
            let (tag, val) = o.iter().next().unwrap();
            let val = val.as_str().unwrap();
            match tag.as_str() {
                "Active" => KeyView::Active(kref(val, intake)),
                "Retiring" => KeyView::Retiring(kref(val, intake)),
                "NoKey" if val == ACTIVE_FILE => KeyView::NoKey(KeyFileName::Active),
                "NoKey" if val == RETIRING_FILE => KeyView::NoKey(KeyFileName::Retiring),
                t => panic!("view {t}"),
            }
        }
        other => panic!("view {other}"),
    }
}

fn view_json(v: &KeyView) -> Value {
    match v {
        KeyView::None => json!("None"),
        KeyView::Failed => json!("Failed"),
        KeyView::Active(k) => json!({"Active": label(k)}),
        KeyView::Retiring(k) => json!({"Retiring": label(k)}),
        KeyView::NoKey(f) => json!({"NoKey": f.file_name()}),
    }
}

/// The run's intake for a `usable` input: the key's intake when usable, another when not.
fn run_intake(usable: &Value) -> &'static str {
    match usable.as_str() {
        Some("NotUsable") => ELSEWHERE,
        _ => INTAKE,
    }
}

fn name_of(label: &str) -> Name {
    Name(Sha256::digest(label.as_bytes()).into())
}

fn case_of(label: &str) -> CaseId {
    CaseId(Sha256::digest(label.as_bytes())[..16].try_into().unwrap())
}

fn token_of(label: &str) -> Token {
    Token(Sha256::digest(label.as_bytes())[..8].try_into().unwrap())
}

fn message_of(m: &Value) -> CaseMessage {
    let case = case_of(s(m, "case"));
    match s(m, "form") {
        "over" => CaseMessage::over(case, 1).unwrap(),
        _ => {
            let seen: BTreeSet<Token> = m["seen"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| token_of(t.as_str().unwrap()))
                .collect();
            CaseMessage::snapshot(case, 1, seen, Outcome::EMPTY, &Limits::V2).unwrap()
        }
    }
}

/// A slot of `rows.json` (R44).
fn slot(word: &str) -> Slot {
    match word {
        "absent" => Slot::Absent,
        "unreadable" => Slot::Unreadable,
        "no-message" => Slot::NoMessage,
        "message" => Slot::Message,
        w => panic!("slot {w}"),
    }
}

/// `answers.json`'s vector `name`, classified.
fn answer_class(answers: &BTreeMap<String, Value>, name: &str) -> AnswerClass {
    let v = &answers[name];
    let req = &v["request"];
    let kind = match s(req, "kind") {
        "case" => RequestKind::Case,
        "forget" => RequestKind::Forget,
        "link" => RequestKind::Link,
        "link_status" => RequestKind::LinkStatus,
        "unlink" => RequestKind::Unlink,
        k => panic!("kind {k}"),
    };
    let body: Vec<u8> = match (&v["body"], v.get("body_hex")) {
        (Value::String(b), _) => b.as_bytes().to_vec(),
        (_, Some(Value::String(h))) => unhex(h),
        _ => Vec::new(),
    };
    let retry_after = v
        .get("headers")
        .and_then(|h| h.get("Retry-After"))
        .and_then(Value::as_str);
    classify(
        kind,
        &Name::from_hex(s(req, "name")).unwrap(),
        v["status"].as_u64().map(|x| x as u16),
        &body,
        retry_after.map(str::as_bytes),
        &Limits::V2,
    )
}

fn class_row(c: &AnswerClass) -> &'static str {
    match c {
        AnswerClass::Confirmed(_) => "confirmed",
        AnswerClass::Gone => "410",
        AnswerClass::RefusedForGood(_) => "refused-for-good",
        AnswerClass::Conflict => "409",
        AnswerClass::NotFound => "404",
        AnswerClass::TooMany { .. } => "429",
        AnswerClass::Other => "anything-else",
    }
}

fn reaction_json(r: &Reaction) -> Value {
    let file = match r.file {
        None => Value::Null,
        Some(FileStep::RenameOk) => json!("RenameOk"),
        Some(FileStep::Keep) => json!("Keep"),
        Some(FileStep::RemoveQueued) => json!("RemoveQueued"),
        Some(FileStep::DueAt(t)) => json!({"DueAt": t}),
    };
    let key = match &r.key {
        None => Value::Null,
        Some(KeyStep::C7(k)) => json!({"C7": label(k)}),
        Some(KeyStep::Drop(k)) => json!({"Drop": label(k)}),
    };
    let exit = match r.exit {
        None => Value::Null,
        Some(Exit::Nonzero) => json!("Nonzero"),
    };
    json!({"file": file, "key": key, "exit": exit})
}

fn row(v: &Value, answers: &BTreeMap<String, Value>) -> Result<(), String> {
    let i = &v["input"];
    let e = &v["expect"];
    let dbg = |x: &dyn std::fmt::Debug| json!(format!("{x:?}"));
    match s(v, "fn") {
        "key_view" => same(view_json(&read_files(i)), e),
        "usable" => {
            let intake = i["key_intake"].as_str().unwrap_or(INTAKE);
            let view = view_in(&i["view"], intake);
            let got = if usable(&view, s(i, "run_intake")).is_some() {
                "Usable"
            } else {
                "NotUsable"
            };
            same(json!(got), e)
        }
        "allowed" => {
            let facts = RunFacts {
                build_on: i["build_on"].as_bool().unwrap(),
                telemetry_on: i["telemetry_on"].as_bool().unwrap(),
                notice_level: i["notice_level"].as_u64().map(|l| l as u32),
                context: match s(i, "context") {
                    "run" => RunContext::Run,
                    "child" => RunContext::Child,
                    "reviewer-worktree" => RunContext::ReviewerWorktree,
                    "plugin" => RunContext::Plugin,
                    c => panic!("context {c}"),
                },
            };
            let got = if allowed(&facts) {
                "Allowed"
            } else {
                "NotAllowed"
            };
            same(json!(got), e)
        }
        "make" => {
            let got = match make(&read_files(i)) {
                Make::Create => json!("Create"),
                Make::Answer(k) => json!({"Answer": label(&k)}),
                Make::NoAnswer => json!("NoAnswer"),
                Make::Failed => json!("Failed"),
            };
            same(got, e)
        }
        "c1" => {
            let answered = match &i["make"] {
                Value::String(x) if x == "Create" => Some(kref("new", INTAKE)),
                Value::Object(o) => o.get("Answer").map(|k| kref(k.as_str().unwrap(), INTAKE)),
                _ => None,
            };
            let got = match c1(answered.as_ref(), run_intake(&i["usable"])) {
                C1::Remember(k) => json!({"Remember": label(&k)}),
                C1::Nothing => json!("Nothing"),
            };
            same(got, e)
        }
        "retire" => same(dbg(&retire(&kref(s(i, "k"), INTAKE), &read_files(i))), e),
        "drop" => same(dbg(&drop(&kref(s(i, "k"), INTAKE), &read_files(i))), e),
        "c1e" => {
            let remembered = i["remembered"].as_str().map(|l| kref(l, INTAKE));
            let got = match c1e(remembered.as_ref(), &view_in(&i["view"], INTAKE)) {
                C1e::Mark(k) => json!({"Mark": label(&k)}),
                C1e::NoMark => json!("NoMark"),
            };
            same(got, e)
        }
        "c0" => {
            let listing: Vec<Folder> = i["listing"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| Folder {
                    name: voter_hex(s(f, "folder")),
                    files: f["files"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| {
                            let file = s(x, "file");
                            let listed = if x["unreadable"].as_bool() == Some(true) {
                                Listed::Unreadable
                            } else if x["message"].as_bool().unwrap() {
                                let (stem, ok) = match file.strip_suffix(OK_SUFFIX) {
                                    Some(stem) => (stem, true),
                                    None => (file, false),
                                };
                                Listed::Message {
                                    name: name_of(stem),
                                    ok,
                                    due: x["due"].as_u64().unwrap_or(0),
                                }
                            } else {
                                Listed::NoMessage
                            };
                            (file.to_string(), listed)
                        })
                        .collect(),
                })
                .collect();
            let plan = c0(
                i["allowed"].as_bool().unwrap(),
                i["try_lock"].as_bool().unwrap(),
                &view_in(&i["view"], INTAKE),
                run_intake(&i["usable"]),
                &listing,
                i["now"].as_u64().unwrap(),
            );
            let at = |set: &BTreeSet<FileAt>| -> Vec<String> {
                set.iter()
                    .map(|(d, f)| format!("{}/{f}", label_of_voter(d)))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect()
            };
            let folders: BTreeSet<String> = plan
                .remove_folders
                .iter()
                .map(|d| label_of_voter(d))
                .collect();
            let mut got = json!({
                "remove_folders": folders,
                "remove_files": at(&plan.remove_files),
                "send": at(&plan.send),
                "c5": plan.c5.as_ref().map(label),
            });
            // a null list is not compared
            for k in ["remove_folders", "remove_files", "send", "c5"] {
                if e.get(k).is_none() || (e[k].is_null() && k != "c5") {
                    got[k] = e.get(k).cloned().unwrap_or(Value::Null);
                }
            }
            same(got, e)
        }
        "stops" => same(dbg(&stops(i["status"].as_u64().map(|x| x as u16))), e),
        "message_file" => {
            let got =
                match decode_message_file(s(i, "file"), s(i, "folder"), s(i, "text").as_bytes()) {
                    Ok(m) => {
                        json!({"Message": {"name": m.name.to_hex(), "ok": m.ok, "due": m.due}})
                    }
                    Err(_) => json!("NoMessage"),
                };
            same(got, e)
        }
        "c2_write" => same(
            dbg(&c2_write(
                &view_in(&i["view"], INTAKE),
                run_intake(&i["usable"]),
                s(i, "case") == "snapshot",
                FileNow {
                    queued: slot(s(i, "queued")),
                    ok: slot(s(i, "ok")),
                },
            )),
            e,
        ),
        "prune" => {
            let folder: Vec<PruneEntry> = i["folder"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| PruneEntry {
                    file: s(f, "file").into(),
                    message: match s(f, "form") {
                        "no-message" | "unreadable" => None,
                        _ => Some(message_of(f)),
                    },
                })
                .collect();
            same(
                json!({"MayRemove": prune(&message_of(&i["new"]), &folder)}),
                e,
            )
        }
        "on_answer" => {
            let class = answer_class(answers, s(i, "answer"));
            if class_row(&class) != s(i, "class") {
                return Err(format!("class {class:?} against {}", i["class"]));
            }
            if let (AnswerClass::TooMany { delay }, Some(d)) = (&class, i["delay"].as_u64()) {
                if *delay != d {
                    return Err(format!("delay {delay} against {d}"));
                }
            }
            let k = kref(s(i, "signed_by"), INTAKE);
            let sent = match s(i, "kind") {
                "case" => Sent::Case(k),
                "forget" => Sent::Forget(
                    k,
                    match s(i, "by") {
                        "c4" => By::C4,
                        "sender" => By::Sender,
                        b => panic!("by {b}"),
                    },
                ),
                x => panic!("kind {x}"),
            };
            let (queued, ok) = match i["file"].as_str() {
                Some("queued") | None => (Slot::Message, Slot::Absent),
                Some("gone") => (Slot::Absent, Slot::Absent),
                Some("ok") => (Slot::Absent, Slot::Message),
                Some("both") => (Slot::Message, Slot::Message),
                Some("ok-unreadable") => (Slot::Message, Slot::Unreadable),
                Some("ok-no-message") => (Slot::Message, Slot::NoMessage),
                Some("queued-no-message") => (Slot::NoMessage, Slot::Absent),
                Some("queued-unreadable") => (Slot::Unreadable, Slot::Absent),
                Some(f) => panic!("file {f}"),
            };
            let file = FileNow { queued, ok };
            same(
                reaction_json(&on_answer(&sent, &class, i["now"].as_u64().unwrap(), file)),
                e,
            )
        }
        "c7" => {
            let got = match c7(&view_in(&i["view"], INTAKE), &kref(s(i, "j"), INTAKE)) {
                C7::RetireThenC5(k) => json!({"RetireThenC5": label(&k)}),
                C7::C5(k) => json!({"C5": label(&k)}),
                C7::Nothing => json!("Nothing"),
                C7::Failed => json!("Failed"),
            };
            same(got, e)
        }
        "c4" => {
            let round = i["round"].as_u64().unwrap() as u32;
            let got = match c4(&view_in(&i["view"], INTAKE), round) {
                C4::EndZero => json!("EndZero"),
                C4::Retire(k) => json!({"Retire": label(&k)}),
                C4::C5(k) => json!({"C5": label(&k)}),
                C4::Nonzero(C4Failure::Read) => json!({"Nonzero": "read"}),
                C4::Nonzero(C4Failure::Rounds) => json!({"Nonzero": "rounds"}),
                C4::Nonzero(C4Failure::File(f)) => json!({"Nonzero": f.file_name()}),
            };
            same(got, e)
        }
        "c4_after" => {
            let k = kref(s(i, "k"), INTAKE);
            let step = match (s(i, "step"), s(i, "result")) {
                ("retire", "Rename") => C4Step::Retire(RetireOp::Rename),
                ("retire", "NoChange") => C4Step::Retire(RetireOp::NoChange),
                ("retire", "Failed") => C4Step::Retire(RetireOp::Failed),
                ("forget", "Confirmed") => C4Step::Forget { confirmed: true },
                ("forget", "NotConfirmed") => C4Step::Forget { confirmed: false },
                ("drop", "RemoveFolderThenFile") => C4Step::Drop(DropOp::RemoveFolderThenFile),
                ("drop", "NoChange") => C4Step::Drop(DropOp::NoChange),
                ("drop", "Failed") => C4Step::Drop(DropOp::Failed),
                (st, r) => panic!("step {st} {r}"),
            };
            let got = match c4_after(step, &k) {
                C4After::ReadAgain => json!("ReadAgain"),
                C4After::Drop(k) => json!({"Drop": label(&k)}),
                C4After::Nonzero => json!({"Nonzero": "step"}),
            };
            same(got, e)
        }
        f => Err(format!("fn {f}")),
    }
}

#[test]
fn rows_vectors() {
    let r = corpus(include_str!("../vectors/rows.json"));
    let a = corpus(c3_votes::vectors::ANSWERS);
    let answers: BTreeMap<String, Value> = a["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (s(v, "name").to_string(), v.clone()))
        .collect();
    each(r["vectors"].as_array().unwrap(), |v| row(v, &answers));
}

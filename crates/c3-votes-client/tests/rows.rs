//! `rows` row by row (section 4, section 5 C0-C7 with notes a-h, rulings R12-R15, R18, R26-R33; C6 is in `tests/github.rs`)
//! and the bytes of the key file and of a message file (section 4, K2, K5).

mod common;

use std::collections::BTreeSet;

use c3_votes::{CaseId, CaseMessage, Limits, Outcome, Payload, Token};
use c3_votes_client::rows::*;
use c3_votes_client::words::Key;
use common::{seed_a, seed_b};

const NOW: u64 = 1_800_000_000;
const INTAKE: &str = "https://hub.example";
const HEX_A: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

fn kf(seed: [u8; 32], intake: &str) -> FileRead {
    FileRead::Bytes(encode_key_file(&seed, intake).unwrap())
}

fn kref(seed: [u8; 32], intake: &str) -> KeyRef {
    KeyRef {
        voter: Key::from_seed(seed).voter(),
        intake: intake.into(),
    }
}

fn a() -> KeyRef {
    kref(seed_a(), INTAKE)
}

fn b() -> KeyRef {
    kref(seed_b(), INTAKE)
}

fn garbage() -> FileRead {
    FileRead::Bytes(b"not a key\n".to_vec())
}

// ------------------------------------------------------------------------- the key file (K2)

// Section 4: "C3 writes a key file as: the seed as 64 lowercase hex digits, a line feed, the
// intake's address, a line feed."
#[test]
fn k2_a_key_file_as_written() {
    let bytes = encode_key_file(&seed_a(), INTAKE).unwrap();
    assert_eq!(bytes, format!("{HEX_A}\n{INTAKE}\n").as_bytes());
    let read = decode_key_file(&bytes).unwrap();
    assert_eq!((read.seed, read.intake.as_str()), (seed_a(), INTAKE));
    // an intake that would not read back is not written
    assert!(encode_key_file(&seed_a(), "  ").is_none());
    assert!(encode_key_file(&seed_a(), "a\nb").is_none());
    // K21: the seed is not in a Debug of what the file holds
    let shown = format!("{read:?}");
    assert!(
        !shown.contains("0001020304") && shown.contains(INTAKE),
        "{shown}"
    );
}

// Section 4: "It reads a file as a key when the first line - a byte-order mark and white space at
// both ends removed - is 64 hex digits in either case, and the second line, trimmed the same way,
// is not empty". R31: "The file is UTF-8 text or it holds no key. One byte-order mark is removed,
// only at the very start of the file; then white space at both ends of each of the two lines ...
// White space before the mark, a second mark, a second line that is not UTF-8: no key."
#[test]
fn k2_r31_what_reads_as_a_key() {
    let upper = HEX_A.to_uppercase();
    let reads = |s: &str| decode_key_file(s.as_bytes());
    for ok in [
        format!("{HEX_A}\n{INTAKE}\n"),
        format!("\u{feff}{HEX_A}\n{INTAKE}\n"),
        format!("\u{feff} \t{upper} \r\n  {INTAKE}\u{3000}\r\n"),
        format!("{HEX_A}\n{INTAKE}"),
        format!("{HEX_A}\n{INTAKE}\nwhatever follows\n"),
    ] {
        let k = reads(&ok).unwrap_or_else(|| panic!("{ok:?}"));
        assert_eq!((k.seed, k.intake.as_str()), (seed_a(), INTAKE), "{ok:?}");
    }
    for bad in [
        String::new(),
        format!("{HEX_A}\n"),
        format!("{HEX_A}\n   \n"),
        HEX_A.to_string(),
        format!("{}\n{INTAKE}\n", &HEX_A[..63]),
        format!("{HEX_A}0\n{INTAKE}\n"),
        format!("{}g\n{INTAKE}\n", &HEX_A[..63]),
        format!("{INTAKE}\n{HEX_A}\n"),
        format!("{HEX_A} x\n{INTAKE}\n"),
        // white space before the mark; a second mark
        format!(" \u{feff}{HEX_A}\n{INTAKE}\n"),
        format!("\u{feff}\u{feff}{HEX_A}\n{INTAKE}\n"),
    ] {
        assert!(reads(&bad).is_none(), "{bad:?}");
    }
    // not UTF-8: anywhere in the file
    let mut b = format!("{HEX_A}\n{INTAKE}\n").into_bytes();
    b.extend_from_slice(&[0xff, b'\n']);
    assert!(decode_key_file(&b).is_none());
    let mut b = format!("{HEX_A}\n").into_bytes();
    b.extend_from_slice(&[0xc3, 0x28, b'\n']);
    assert!(decode_key_file(&b).is_none());
}

// ---------------------------------------------------------------------- the key-state read (E1)

// Section 4: "arena.key.retiring there - retiring, whatever else is there; else arena.key there -
// active; else none." (E1) "A read that does not get the lock is a failed step"; R12 (made exact):
// a key file that holds no key - a failed step that names it; "with arena.key.retiring holding k
// and arena.key holding no key the read is Retiring(k)".
#[test]
fn e1_r12_the_key_state_read() {
    let none = FileRead::Absent;
    assert_eq!(key_view(true, &none, &none), KeyView::None);
    assert_eq!(
        key_view(true, &none, &kf(seed_a(), INTAKE)),
        KeyView::Active(a())
    );
    assert_eq!(
        key_view(true, &kf(seed_a(), INTAKE), &none),
        KeyView::Retiring(a())
    );
    // retiring, whatever else is there
    for beside in [kf(seed_b(), INTAKE), garbage(), FileRead::Unreadable] {
        assert_eq!(
            key_view(true, &kf(seed_a(), INTAKE), &beside),
            KeyView::Retiring(a()),
            "{beside:?}"
        );
    }
    // no lock: a failed step, whatever the files hold
    assert_eq!(
        key_view(false, &none, &kf(seed_a(), INTAKE)),
        KeyView::Failed
    );
    assert_eq!(key_view(false, &none, &none), KeyView::Failed);
    // R12: the file the read decides by holds no key, or cannot be read now
    assert_eq!(
        key_view(true, &garbage(), &none),
        KeyView::NoKey(KeyFileName::Retiring)
    );
    assert_eq!(
        key_view(true, &garbage(), &kf(seed_a(), INTAKE)),
        KeyView::NoKey(KeyFileName::Retiring)
    );
    assert_eq!(
        key_view(true, &none, &garbage()),
        KeyView::NoKey(KeyFileName::Active)
    );
    assert_eq!(
        key_view(true, &FileRead::Unreadable, &kf(seed_a(), INTAKE)),
        KeyView::NoKey(KeyFileName::Retiring)
    );
    assert_eq!(
        key_view(true, &none, &FileRead::Unreadable),
        KeyView::NoKey(KeyFileName::Active)
    );
    assert_eq!(KeyFileName::Active.file_name(), "arena.key");
    assert_eq!(KeyFileName::Retiring.file_name(), "arena.key.retiring");
}

// Section 1 "usable": "it is the active key and names the intake this run is configured for - two
// addresses are the same when they are equal after white space at both ends and slashes at the
// end are removed."
#[test]
fn usable_is_the_active_key_of_the_runs_intake() {
    let view = KeyView::Active(kref(seed_a(), "https://hub.example/"));
    for same in [
        "https://hub.example",
        " https://hub.example// ",
        "https://hub.example/",
    ] {
        assert!(usable(&view, same).is_some(), "{same}");
    }
    for other in [
        "https://hub.example/x",
        "http://hub.example",
        "https://HUB.example",
        "",
    ] {
        assert!(usable(&view, other).is_none(), "{other}");
    }
    assert!(usable(&KeyView::Retiring(a()), INTAKE).is_none());
    assert!(usable(&KeyView::None, INTAKE).is_none());
    assert!(usable(&KeyView::Failed, INTAKE).is_none());
}

// Section 1 "allowed" (K7): the build has the votes on - false in a child run, a reviewer's worktree
// and under the plugin's spelling (R15, made exact) -, telemetry is on for the run (R16), the notice
// is on record: a level of 2 or more (R18, R32).
#[test]
fn k7_allowed() {
    let on = RunFacts {
        build_on: true,
        telemetry_on: true,
        notice_level: Some(2),
        context: RunContext::Run,
    };
    assert!(allowed(&on));
    assert!(allowed(&RunFacts {
        notice_level: Some(3),
        ..on
    }));
    let off: [fn(&mut RunFacts); 7] = [
        |f| f.build_on = false,
        |f| f.telemetry_on = false,
        |f| f.notice_level = Some(1),
        |f| f.notice_level = None,
        |f| f.context = RunContext::Child,
        |f| f.context = RunContext::ReviewerWorktree,
        |f| f.context = RunContext::Plugin,
    ];
    for (i, spoil) in off.iter().enumerate() {
        let mut f = on;
        spoil(&mut f);
        assert!(!allowed(&f), "fact {i}");
    }
    assert!(votes_on(true, RunContext::Run));
    assert!(!votes_on(true, RunContext::Child));
}

// ----------------------------------------------------------------------- make, retire, drop

// Section 4: `make` - "if neither key file is there, create arena.key with a new key that names the
// run's intake; it answers with the active key there is afterwards, if any"; `retire(k)` - "if
// arena.key holds k and there is no arena.key.retiring"; `drop(k)` - "if arena.key.retiring holds
// k, remove arena-msg/<k> and then that file". "An operation whose condition does not hold changes
// nothing." A failed read changes nothing (E1, R12).
#[test]
fn k3_make_retire_drop() {
    assert_eq!(make(&KeyView::None), Make::Create);
    assert_eq!(make(&KeyView::Active(a())), Make::Answer(a()));
    assert_eq!(make(&KeyView::Retiring(a())), Make::NoAnswer);
    assert_eq!(make(&KeyView::Failed), Make::Failed);
    assert_eq!(make(&KeyView::NoKey(KeyFileName::Active)), Make::Failed);

    assert_eq!(retire(&a(), &KeyView::Active(a())), RetireOp::Rename);
    for v in [KeyView::Active(b()), KeyView::Retiring(a()), KeyView::None] {
        assert_eq!(retire(&a(), &v), RetireOp::NoChange, "{v:?}");
    }
    assert_eq!(
        drop(&a(), &KeyView::Retiring(a())),
        DropOp::RemoveFolderThenFile
    );
    for v in [KeyView::Retiring(b()), KeyView::Active(a()), KeyView::None] {
        assert_eq!(drop(&a(), &v), DropOp::NoChange, "{v:?}");
    }
    for v in [KeyView::Failed, KeyView::NoKey(KeyFileName::Retiring)] {
        assert_eq!(retire(&a(), &v), RetireOp::Failed);
        assert_eq!(drop(&a(), &v), DropOp::Failed);
    }
    // a key names its intake for good: the same seed with another intake is another file's key
    assert_ne!(kref(seed_a(), "https://other.example"), a());
}

// ------------------------------------------------------------------------------- C1, C1e, C1x

// Row C1: "none: make; remember the key it answers with if that key is usable | active(k): remember k
// if it is usable | retiring(k): remember nothing". Row C1e: "the active key is the one
// remembered: write mark(k) into its ledger entry; otherwise no mark".
#[test]
fn c1_and_c1e() {
    assert_eq!(c1(Some(&a()), INTAKE), C1::Remember(a()));
    assert_eq!(c1(Some(&a()), "https://elsewhere.example"), C1::Nothing);
    assert_eq!(c1(None, INTAKE), C1::Nothing);
    // C1e, state as it is THEN
    assert_eq!(c1e(Some(&a()), &KeyView::Active(a())), C1e::Mark(a()));
    for then in [
        KeyView::Active(b()),
        KeyView::Retiring(a()),
        KeyView::None,
        KeyView::Failed,
        KeyView::NoKey(KeyFileName::Active),
    ] {
        assert_eq!(c1e(Some(&a()), &then), C1e::NoMark, "{then:?}");
    }
    // nothing remembered (C1 of a retiring key; C1x: a run that is not allowed runs no C1)
    assert_eq!(c1e(None, &KeyView::Active(a())), C1e::NoMark);
}

// ----------------------------------------------------------------------------------------- C2

fn message(key: &Key, case: u8, tokens: &[u8]) -> (CaseMessage, Vec<u8>, c3_votes::Name) {
    let seen: BTreeSet<Token> = tokens.iter().map(|&t| Token([t; 8])).collect();
    let m =
        CaseMessage::snapshot(CaseId([case; 16]), 1, seen, Outcome::EMPTY, &Limits::V2).unwrap();
    let signed = key.sign(&Payload::Case(m.clone()));
    (m, signed.body, signed.name)
}

// Row C2: "k usable: every case that is mine, contested and decided: make the snapshot; if neither
// <name> nor <name>.ok is there, write <name> ... k not usable: nothing"; (E1) a failed read: no
// snapshot, said once; (E10) the pair: the queued one is removed; R30: C2 without a snapshot
// changes no file.
#[test]
fn c2_and_its_write() {
    let act = KeyView::Active(a());
    assert_eq!(c2(&act, INTAKE), C2::Snapshots(a()));
    assert_eq!(c2(&act, "https://elsewhere.example"), C2::Nothing);
    assert_eq!(c2(&KeyView::Retiring(a()), INTAKE), C2::Nothing);
    assert_eq!(c2(&KeyView::None, INTAKE), C2::Nothing);
    assert_eq!(c2(&KeyView::Failed, INTAKE), C2::Failed);
    assert_eq!(
        c2(&KeyView::NoKey(KeyFileName::Retiring), INTAKE),
        C2::Failed
    );
    // R44: the four slots of `<name>` against the four of `<name>.ok`
    use Slot::{Absent, Message, NoMessage, Unreadable};
    let slots = [Absent, Unreadable, NoMessage, Message];
    for queued in slots {
        for ok in slots {
            let file = FileNow { queued, ok };
            let want = match (queued, ok) {
                // E10: an `.ok` that is a message acknowledges; the queued copy goes, unsent
                (Message, Message) => C2Write::RemoveQueued,
                // a message `.ok` stands, an unreadable one vetoes
                (_, Message | Unreadable) => C2Write::Skip,
                // a queued message, or one that cannot be read, is left as it is
                (Message | Unreadable, _) => C2Write::Skip,
                // nothing there, or no message at either name: written (F49-2, F07-1)
                (Absent | NoMessage, Absent | NoMessage) => C2Write::Write,
            };
            assert_eq!(c2_write(&act, INTAKE, true, file), want, "{file:?}");
            assert_eq!(c2_write(&act, INTAKE, false, file), C2Write::Nothing);
            assert_eq!(
                c2_write(&act, "https://x.example", true, file),
                C2Write::Nothing
            );
            assert_eq!(
                c2_write(&KeyView::Failed, INTAKE, true, file),
                C2Write::Failed
            );
        }
    }
}

// R44: a slot is read from the content - a file there that does not decode as the message of its name
// and folder is no message; one that cannot be read is unreadable, never absent.
#[test]
fn r44_a_slot_is_read_from_the_content() {
    let k = Key::from_seed(seed_a());
    let own = k.voter().to_hex();
    let (_, body, name) = message(&k, 1, &[1]);
    let bytes = encode_message_file(NOW, &body);
    let q = message_file_name(&name, false);
    let ok = message_file_name(&name, true);
    assert_eq!(Slot::of(&q, &own, &FileRead::Absent), Slot::Absent);
    assert_eq!(Slot::of(&q, &own, &FileRead::Unreadable), Slot::Unreadable);
    assert_eq!(
        Slot::of(&q, &own, &FileRead::Bytes(bytes.clone())),
        Slot::Message
    );
    assert_eq!(
        Slot::of(&ok, &own, &FileRead::Bytes(bytes.clone())),
        Slot::Message
    );
    for no in [
        Vec::new(),
        b"garbage".to_vec(),
        bytes[..bytes.len() - 1].to_vec(),
    ] {
        assert_eq!(Slot::of(&ok, &own, &FileRead::Bytes(no)), Slot::NoMessage);
    }
    let other = Key::from_seed(seed_b()).voter().to_hex();
    assert_eq!(
        Slot::of(&q, &other, &FileRead::Bytes(bytes)),
        Slot::NoMessage,
        "another voter's folder"
    );
}

// Section 4 (K6): C2 "may remove, in the same folder, .ok files - acknowledged ones only - of
// case-form snapshots of the same case whose tokens are a strict subset of the new one's ... A
// queued file is never removed that way, and an over file takes no part in it."
#[test]
fn k6_prune() {
    let entry = |file: &str, case: u8, tokens: Option<&[u8]>| PruneEntry {
        file: file.into(),
        message: Some(match tokens {
            Some(t) => CaseMessage::snapshot(
                CaseId([case; 16]),
                1,
                t.iter().map(|&x| Token([x; 8])).collect(),
                Outcome::EMPTY,
                &Limits::V2,
            )
            .unwrap(),
            None => CaseMessage::over(CaseId([case; 16]), 1).unwrap(),
        }),
    };
    let mut folder = vec![
        entry("subset1.ok", 1, Some(&[1])),
        entry("subset2.ok", 1, Some(&[1, 2])),
        entry("same.ok", 1, Some(&[1, 2, 3])),
        entry("other-tokens.ok", 1, Some(&[1, 4])),
        entry("queued", 1, Some(&[2])),
        entry("other-case.ok", 2, Some(&[1])),
        entry("over.ok", 1, None),
    ];
    let new = entry("new", 1, Some(&[1, 2, 3])).message.unwrap();
    let removed = prune(&new, &folder);
    assert_eq!(
        removed,
        ["subset1.ok", "subset2.ok"]
            .map(String::from)
            .into_iter()
            .collect()
    );
    let new_over = CaseMessage::over(CaseId([1; 16]), 1).unwrap();
    assert!(prune(&new_over, &folder).is_empty());
    // R44, E10 before K6 (F47-4, F02-2): an `.ok` stays while a file named `<name>` is listed, in any
    // state - a message, no message, one that cannot be read; an `.ok` that holds no message is
    // not pruned either
    for state in [Some(entry("x", 1, Some(&[1])).message.unwrap()), None] {
        let mut f = folder.clone();
        f.push(PruneEntry {
            file: "subset1".into(),
            message: state,
        });
        assert_eq!(
            prune(&new, &f),
            ["subset2.ok".to_string()].into_iter().collect()
        );
    }
    folder.push(PruneEntry {
        file: "unread.ok".into(),
        message: None,
    });
    assert_eq!(prune(&new, &folder).len(), 2);
}

// ----------------------------------------------------------------------- message files (K5)

// Section 4: "C3 writes a message file as: the due time in seconds since 1970 as a decimal integer,
// a line feed, the request body exactly as section 7 writes it, a line feed. A file under
// arena-msg/<voter>/ that does not read so, or whose name (with .ok or without) is not the name of
// the payload it holds, or whose key is not that voter's, is no message". R33: due time digits
// without sign or leading zeros; the payload a case-form or over-form message; no local signature
// check.
#[test]
fn k5_r33_message_file_bytes() {
    let k = Key::from_seed(seed_a());
    let voter = k.voter().to_hex();
    let (m, body, name) = message(&k, 9, &[1, 2]);
    let bytes = encode_message_file(NOW, &body);
    let mut want = format!("{NOW}\n").into_bytes();
    want.extend_from_slice(&body);
    want.push(b'\n');
    assert_eq!(bytes, want);
    for ok in [false, true] {
        let f = decode_message_file(&message_file_name(&name, ok), &voter, &bytes).unwrap();
        assert_eq!((f.name, f.ok, f.due), (name, ok, NOW));
        assert_eq!((f.body.as_slice(), &f.message), (body.as_slice(), &m));
    }
    // an over-form message is one too
    let over = k.sign(&Payload::Case(
        CaseMessage::over(CaseId([9; 16]), 1).unwrap(),
    ));
    assert!(decode_message_file(
        &over.name.to_hex(),
        &voter,
        &encode_message_file(0, &over.body)
    )
    .is_ok());
    // only the due time is rewritten
    assert_eq!(
        with_due(&bytes, NOW + 5).unwrap(),
        encode_message_file(NOW + 5, &body)
    );
    assert!(with_due(b"no layout", 1).is_none());

    let file = name.to_hex();
    let no = |file: &str, voter: &str, bytes: &[u8]| {
        decode_message_file(file, voter, bytes).unwrap_err()
    };
    assert_eq!(
        no(&file.to_uppercase(), &voter, &bytes),
        NotAMessage::FileName
    );
    assert_eq!(
        no(&format!("{file}.tmp"), &voter, &bytes),
        NotAMessage::FileName
    );
    assert_eq!(no(&file[1..], &voter, &bytes), NotAMessage::FileName);
    assert_eq!(
        no(&file, &voter, &bytes[..bytes.len() - 1]),
        NotAMessage::Layout
    );
    assert_eq!(no(&file, &voter, b"123"), NotAMessage::Layout);
    let mut two = bytes.clone();
    two.extend_from_slice(b"\n");
    assert_eq!(no(&file, &voter, &two), NotAMessage::Layout);
    for due in [
        "",
        "-1",
        "+1",
        "01",
        "1.0",
        "1e3",
        " 1",
        "18446744073709551616",
    ] {
        let mut f = format!("{due}\n").into_bytes();
        f.extend_from_slice(&body);
        f.push(b'\n');
        assert_eq!(no(&file, &voter, &f), NotAMessage::DueTime, "{due:?}");
    }
    // the body exactly as section 7 writes it
    let spaced = String::from_utf8(body.clone())
        .unwrap()
        .replacen(',', ", ", 1);
    assert_eq!(
        no(&file, &voter, &encode_message_file(1, spaced.as_bytes())),
        NotAMessage::Body
    );
    // R33: a bad signature is the hub's to refuse - the file is a message
    let mut bad_sig = String::from_utf8(body.clone()).unwrap();
    let at = bad_sig.len() - 3;
    let flipped = if &bad_sig[at..at + 1] == "0" {
        "1"
    } else {
        "0"
    };
    bad_sig.replace_range(at..at + 1, flipped);
    assert!(
        decode_message_file(&file, &voter, &encode_message_file(1, bad_sig.as_bytes())).is_ok()
    );
    // a forget in the folder of case messages is no message of it
    let forget = k.sign(&Payload::Forget);
    assert_eq!(
        no(
            &forget.name.to_hex(),
            &voter,
            &encode_message_file(1, &forget.body)
        ),
        NotAMessage::NotACase
    );
    // a name that is not its payload's; a key that is not the folder's voter
    let (_, other_body, _) = message(&k, 9, &[3]);
    assert_eq!(
        no(&file, &voter, &encode_message_file(1, &other_body)),
        NotAMessage::NameMismatch
    );
    let kb = Key::from_seed(seed_b());
    assert_eq!(
        no(&file, &kb.voter().to_hex(), &bytes),
        NotAMessage::KeyMismatch
    );
}

// R14: "Uniform in [now, now + 24 h) from the OS source; a due time more than two days ahead of now
// (a clock that was set back) counts as due." R26: "A message is due when its due time is at most
// now."
#[test]
fn r14_r26_due_times() {
    assert_eq!(due_time(NOW, 0), NOW);
    assert_eq!(due_time(NOW, 86_399), NOW + 86_399);
    assert_eq!(due_time(NOW, 86_400), NOW);
    assert!(due_time(NOW, u64::MAX) < NOW + 86_400);
    assert!(is_due(NOW, NOW));
    assert!(is_due(NOW - 1, NOW));
    assert!(!is_due(NOW + 1, NOW));
    assert!(!is_due(NOW + 2 * 86_400, NOW));
    assert!(is_due(NOW + 2 * 86_400 + 1, NOW));
}

// ----------------------------------------------------------------------------------------- C0

fn listed(f: &str, folder: &str, bytes: Vec<u8>) -> (String, Listed) {
    (
        f.to_string(),
        Listed::of(f, folder, &FileRead::Bytes(bytes)),
    )
}

fn at(folder: &str, file: &str) -> FileAt {
    (folder.to_string(), file.to_string())
}

// Row C0: "none: removes every folder under arena-msg/ | active(k): k usable: removes the folders of
// other voters, then C3 for every due message. k not usable: nothing | retiring(k): C5 - whatever
// the folders hold; no case message is sent". K5: no message - removed; (E10) a queued <name>
// beside <name>.ok - removed. R26/R14: due. R27: retiring or not usable - removes nothing. (E1, R12)
// a failed read - nothing. R13: a held try-lock - nothing; note h: only an allowed run has a sender.
#[test]
fn c0_the_sender_plan() {
    let k = Key::from_seed(seed_a());
    let kb = Key::from_seed(seed_b());
    let own = k.voter().to_hex();
    let other = kb.voter().to_hex();
    let (_, due_body, due_name) = message(&k, 1, &[1]);
    let (_, later_body, later_name) = message(&k, 2, &[1]);
    let (_, ahead_body, ahead_name) = message(&k, 3, &[1]);
    let (_, pair_body, pair_name) = message(&k, 4, &[1]);
    let (_, foreign_body, foreign_name) = message(&kb, 5, &[1]);
    let (_, held_body, held_name) = message(&k, 6, &[1]);
    let (_, alone_body, alone_name) = message(&k, 7, &[1]);
    let q = |n: &c3_votes::Name| message_file_name(n, false);
    let ok = |n: &c3_votes::Name| message_file_name(n, true);
    let files = vec![
        listed(&q(&due_name), &own, encode_message_file(NOW, &due_body)),
        listed(
            &q(&later_name),
            &own,
            encode_message_file(NOW + 10, &later_body),
        ),
        listed(
            &q(&ahead_name),
            &own,
            encode_message_file(NOW + 3 * 86_400, &ahead_body),
        ),
        listed(
            &q(&pair_name),
            &own,
            encode_message_file(NOW - 5, &pair_body),
        ),
        listed(
            &ok(&pair_name),
            &own,
            encode_message_file(NOW - 5, &pair_body),
        ),
        listed(
            &q(&foreign_name),
            &own,
            encode_message_file(NOW, &foreign_body),
        ),
        ("junk".into(), Listed::NoMessage),
        ("locked".into(), Listed::Unreadable),
        // R44 (F47-5): an `.ok` that cannot be read withholds its queued copy - a message, due, and
        // one that is none - from sending and from removal
        listed(&q(&held_name), &own, encode_message_file(NOW, &held_body)),
        (ok(&held_name), Listed::Unreadable),
        ("junk2".into(), Listed::NoMessage),
        ("junk2.ok".into(), Listed::Unreadable),
        // R44 (F49-2): an `.ok` that is no message has no authority: it goes, the queued copy is sent
        listed(&q(&alone_name), &own, encode_message_file(NOW, &alone_body)),
        (ok(&alone_name), Listed::NoMessage),
    ];
    assert_eq!(
        files[5].1,
        Listed::NoMessage,
        "a key that is not the folder's voter"
    );
    let listing = vec![
        Folder {
            name: own.clone(),
            files,
        },
        Folder {
            name: other.clone(),
            files: vec![listed(
                &q(&foreign_name),
                &other,
                encode_message_file(1, &foreign_body),
            )],
        },
        Folder {
            name: "stray".into(),
            files: vec![],
        },
    ];
    let active = KeyView::Active(a());
    let plan = c0(true, true, &active, INTAKE, &listing, NOW);
    assert_eq!(
        plan.remove_folders,
        [other.clone(), "stray".to_string()].into_iter().collect()
    );
    assert_eq!(
        plan.remove_files,
        [
            at(&own, &q(&pair_name)),
            at(&own, &q(&foreign_name)),
            at(&own, "junk"),
            at(&own, &ok(&alone_name)),
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(
        plan.send,
        [
            at(&own, &q(&due_name)),
            at(&own, &q(&ahead_name)),
            at(&own, &q(&alone_name))
        ]
        .into_iter()
        .collect()
    );
    assert_eq!((plan.c5.as_ref(), plan.failed), (None, false));

    // not usable: nothing (R27); none: every folder; retiring: C5 only (R27); a failed read: nothing
    assert!(c0(
        true,
        true,
        &active,
        "https://elsewhere.example",
        &listing,
        NOW
    )
    .is_nothing());
    let none = c0(true, true, &KeyView::None, INTAKE, &listing, NOW);
    assert_eq!(
        none.remove_folders,
        [own.clone(), other, "stray".into()].into_iter().collect()
    );
    assert!(none.send.is_empty() && none.remove_files.is_empty() && none.c5.is_none());
    let retiring = c0(true, true, &KeyView::Retiring(a()), INTAKE, &listing, NOW);
    assert_eq!(retiring.c5, Some(a()));
    assert!(retiring.remove_folders.is_empty() && retiring.send.is_empty());
    for failed in [KeyView::Failed, KeyView::NoKey(KeyFileName::Active)] {
        let p = c0(true, true, &failed, INTAKE, &listing, NOW);
        assert!(p.is_nothing() && p.failed);
    }
    // not allowed, or the try-lock held elsewhere: nothing
    assert!(c0(false, true, &active, INTAKE, &listing, NOW).is_nothing());
    assert!(c0(true, false, &active, INTAKE, &listing, NOW).is_nothing());
}

// R13: "it stops at the first no-answer, 503 or 429"; R28: after a 410 "sends no further case
// message in that run".
#[test]
fn r13_r28_stops() {
    for s in [None, Some(503), Some(429), Some(410)] {
        assert_eq!(stops(s), Next::Stop, "{s:?}");
    }
    for s in [200, 400, 401, 403, 404, 409, 413, 500, 502] {
        assert_eq!(stops(Some(s)), Next::GoOn, "{s}");
    }
}

// --------------------------------------------------------------------------------- C4, C5, C7

// Row C4 and notes a, b, R29: "none: ... Ends zero | active(k): retire(k); then again from the state
// the files show | retiring(k): C5; when it was confirmed, again"; "It stops, nonzero, at the first
// step that fails (retire, a forget that is not confirmed, drop) - a step whose condition no longer
// holds because another process did it is not a failure"; R12: a key file that holds no key -
// nonzero, named; R29: eight rounds, then one more read decides.
#[test]
fn c4_rounds() {
    assert_eq!(c4(&KeyView::None, 1), C4::EndZero);
    assert_eq!(c4(&KeyView::None, 9), C4::EndZero);
    assert_eq!(c4(&KeyView::Active(a()), 1), C4::Retire(a()));
    assert_eq!(c4(&KeyView::Retiring(a()), 8), C4::C5(a()));
    assert_eq!(
        c4(&KeyView::Retiring(a()), 9),
        C4::Nonzero(C4Failure::Rounds)
    );
    // R29 with R12 and E1: the read after the eighth round fails with its own reason
    assert_eq!(
        c4(&KeyView::NoKey(KeyFileName::Active), 9),
        C4::Nonzero(C4Failure::File(KeyFileName::Active))
    );
    assert_eq!(c4(&KeyView::Failed, 9), C4::Nonzero(C4Failure::Read));
    assert_eq!(
        c4(&KeyView::NoKey(KeyFileName::Retiring), 1),
        C4::Nonzero(C4Failure::File(KeyFileName::Retiring))
    );
    assert_eq!(c4(&KeyView::Failed, 1), C4::Nonzero(C4Failure::Read));
    let k = a();
    assert_eq!(
        c4_after(C4Step::Retire(RetireOp::Rename), &k),
        C4After::ReadAgain
    );
    assert_eq!(
        c4_after(C4Step::Retire(RetireOp::NoChange), &k),
        C4After::ReadAgain
    );
    assert_eq!(
        c4_after(C4Step::Retire(RetireOp::Failed), &k),
        C4After::Nonzero
    );
    assert_eq!(
        c4_after(C4Step::Forget { confirmed: true }, &k),
        C4After::Drop(a())
    );
    assert_eq!(
        c4_after(C4Step::Forget { confirmed: false }, &k),
        C4After::Nonzero
    );
    assert_eq!(
        c4_after(C4Step::Drop(DropOp::RemoveFolderThenFile), &k),
        C4After::ReadAgain
    );
    assert_eq!(
        c4_after(C4Step::Drop(DropOp::NoChange), &k),
        C4After::ReadAgain
    );
    assert_eq!(c4_after(C4Step::Drop(DropOp::Failed), &k), C4After::Nonzero);
}

/// A tiny file system of the two key files, for whole C4 runs.
#[derive(Clone, Debug)]
struct Files {
    retiring: FileRead,
    active: FileRead,
}

impl Files {
    fn view(&self) -> KeyView {
        key_view(true, &self.retiring, &self.active)
    }
}

/// C4 to its end; `confirm` answers each `forget`. Answers (ends zero, forgets sent).
fn run_c4(files: &mut Files, confirm: impl Fn(&KeyRef) -> bool) -> (bool, Vec<KeyRef>) {
    let mut forgets = Vec::new();
    for round in 1.. {
        let mut next = match c4(&files.view(), round) {
            C4::EndZero => return (true, forgets),
            C4::Nonzero(_) => return (false, forgets),
            C4::Retire(k) => {
                let op = retire(&k, &files.view());
                if op == RetireOp::Rename {
                    files.retiring = std::mem::replace(&mut files.active, FileRead::Absent);
                }
                c4_after(C4Step::Retire(op), &k)
            }
            C4::C5(k) => {
                forgets.push(k.clone());
                let class = if confirm(&k) {
                    c3_votes::AnswerClass::Confirmed(c3_votes::Confirmed::Forget { deleted: 0 })
                } else {
                    c3_votes::AnswerClass::Other
                };
                let r = on_answer(
                    &Sent::Forget(k.clone(), By::C4),
                    &class,
                    NOW,
                    FileNow::default(),
                );
                let confirmed = matches!(r.key, Some(KeyStep::Drop(_)));
                assert_eq!(r.exit.is_some(), !confirmed);
                c4_after(C4Step::Forget { confirmed }, &k)
            }
        };
        if let C4After::Drop(k) = next {
            let op = drop(&k, &files.view());
            if op == DropOp::RemoveFolderThenFile {
                files.retiring = FileRead::Absent;
            }
            next = c4_after(C4Step::Drop(op), &k);
        }
        if next == C4After::Nonzero {
            return (false, forgets);
        }
    }
    unreachable!()
}

// Note b: "a retiring file put back beside a newer active key ends with both deleted at the hub and
// both files gone"; a forget not confirmed stops C4, nonzero, the file stays; R12 (made exact): a
// retiring key beside an active file that holds no key is dropped, then C4 meets the file and ends
// nonzero.
#[test]
fn c4_whole_runs() {
    let mut both = Files {
        retiring: kf(seed_a(), INTAKE),
        active: kf(seed_b(), INTAKE),
    };
    assert_eq!(run_c4(&mut both, |_| true), (true, vec![a(), b()]));
    assert_eq!(both.view(), KeyView::None);

    let mut none = Files {
        retiring: FileRead::Absent,
        active: FileRead::Absent,
    };
    assert_eq!(run_c4(&mut none, |_| true), (true, vec![]));

    let mut refused = Files {
        retiring: FileRead::Absent,
        active: kf(seed_a(), INTAKE),
    };
    assert_eq!(run_c4(&mut refused, |_| false), (false, vec![a()]));
    assert_eq!(refused.view(), KeyView::Retiring(a()));

    let mut garbage_beside = Files {
        retiring: kf(seed_a(), INTAKE),
        active: garbage(),
    };
    assert_eq!(run_c4(&mut garbage_beside, |_| true), (false, vec![a()]));
    assert_eq!(garbage_beside.view(), KeyView::NoKey(KeyFileName::Active));
}

// Row C7: "the hub answers 410 to a request that key j signed (anything but a forget) | none: nothing |
// active(k): j is k: retire(k), then C5 ... j is another key: nothing | retiring(k): j is k: C5.
// Another: nothing".
#[test]
fn c7_rows() {
    assert_eq!(c7(&KeyView::None, &a()), C7::Nothing);
    assert_eq!(c7(&KeyView::Active(a()), &a()), C7::RetireThenC5(a()));
    assert_eq!(c7(&KeyView::Active(b()), &a()), C7::Nothing);
    assert_eq!(c7(&KeyView::Retiring(a()), &a()), C7::C5(a()));
    assert_eq!(c7(&KeyView::Retiring(b()), &a()), C7::Nothing);
    assert_eq!(c7(&KeyView::Failed, &a()), C7::Failed);
}

// Section 7 table, the case column (row C3) and the forget column (row C5), class by class.
#[test]
fn c3_c5_the_answer_table() {
    use c3_votes::{AnswerClass as A, CaseAnswer, Confirmed};
    let queued = FileNow {
        queued: Slot::Message,
        ok: Slot::Absent,
    };
    let case = |c: &A| on_answer(&Sent::Case(a()), c, NOW, queued);
    let forget = |c: &A, by| on_answer(&Sent::Forget(a(), by), c, NOW, queued);
    let ok_case = A::Confirmed(Confirmed::Case(CaseAnswer::Counts));
    let ok_forget = A::Confirmed(Confirmed::Forget { deleted: 3 });
    assert_eq!(case(&ok_case).file, Some(FileStep::RenameOk));
    assert_eq!(case(&A::Gone).key, Some(KeyStep::C7(a())));
    assert_eq!(case(&A::Gone).file, Some(FileStep::Keep));
    for s in [400, 401, 403, 413] {
        assert_eq!(
            case(&A::RefusedForGood(s)).file,
            Some(FileStep::DueAt(NOW + DAY))
        );
    }
    assert_eq!(
        case(&A::TooMany { delay: 7 }).file,
        Some(FileStep::DueAt(NOW + 7))
    );
    for c in [A::Conflict, A::NotFound, A::Other, ok_forget.clone()] {
        assert_eq!(case(&c).file, Some(FileStep::Keep), "{c:?}");
        assert_eq!(case(&c).key, None, "{c:?}");
    }
    for by in [By::C4, By::Sender] {
        let r = forget(&ok_forget, by);
        assert_eq!(
            (r.file, r.key, r.exit),
            (None, Some(KeyStep::Drop(a())), None)
        );
        for c in [
            A::Gone,
            A::RefusedForGood(400),
            A::Conflict,
            A::NotFound,
            A::TooMany { delay: 1 },
            A::Other,
            ok_case.clone(),
        ] {
            let r = forget(&c, by);
            let exit = (by == By::C4).then_some(Exit::Nonzero);
            assert_eq!((r.file, r.key, r.exit), (None, None, exit), "{c:?} {by:?}");
        }
    }
}

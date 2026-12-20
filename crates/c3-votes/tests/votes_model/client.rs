//! The client's rows under the explorer: on every C3 transition the model takes, the row of
//! `c3_votes_client::rows` on the same input must give what the model's own rule gives. Included
//! by `votes_model.rs`, whose header says what is compared and what is not.
//!
//! The adapter maps the model's values to the rows' inputs and the named results back to words
//! of the vectors' vocabulary (`crates/c3-votes-client/vectors/README.md`), with generations for
//! keys; the two words are compared.
//! - A key file holding g: the bytes section 4 says C3 writes, written here - a seed made of
//!   g + 1, the address of the intake g names - and read by the crate's `key_view`.
//! - A key-state read of the model: `key_view` with the lock got (the model has no read that
//!   fails). Where the model's rule asks for the lock itself (`make`, `retire`, `drop`), the lock
//!   as the model has it.
//! - A folder entry: a listed message under the folder of its voter, its name made of the
//!   message id, due now.
//! - An answer: the class of section 7's table it falls in (a lost answer, a `200` that is not
//!   confirmed and no answer are one class: "anything else").

use super::{
    gname, key_view, kv_active, kv_gen, kv_retiring, Cfg, Home, Interner, State, Step, CAP, CLIENT,
    MAX_GENS, OK, PC5_POST, PC_WAIT,
};
use c3_votes::{AnswerClass, CaseAnswer, CaseContent, CaseMessage, Confirmed, Name, VoterId};
use c3_votes_client::rows::{
    self, By, C1e, C2Write, C4After, C4Step, DropOp, Exit, FileNow, FileRead, FileStep, Folder,
    KeyStep, Listed, Make, PruneEntry, Reaction, RetireOp, SenderPlan, Sent, Slot, C1, C2, C4, C7,
    MAX_ROUNDS,
};
use c3_votes_client::{Key, KeyRef, KeyView};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

// ------------------------------------------------------------------ the crate's functions

/// The crate's client rows as the explorer calls them; a planted test puts wrappers from
/// `mod spoiled` here.
#[derive(Clone, Copy)]
pub struct ClientRows {
    pub key_view: fn(bool, &FileRead, &FileRead) -> KeyView,
    pub usable: for<'v> fn(&'v KeyView, &str) -> Option<&'v KeyRef>,
    pub make: fn(&KeyView) -> Make,
    pub c1: fn(Option<&KeyRef>, &str) -> C1,
    pub c1e: fn(Option<&KeyRef>, &KeyView) -> C1e,
    pub retire: fn(&KeyRef, &KeyView) -> RetireOp,
    pub drop: fn(&KeyRef, &KeyView) -> DropOp,
    pub c2: fn(&KeyView, &str) -> C2,
    pub c2_write: fn(&KeyView, &str, bool, FileNow) -> C2Write,
    pub prune: fn(&CaseMessage, &[PruneEntry]) -> BTreeSet<String>,
    pub c0: C0Fn,
    pub on_answer: fn(&Sent, &AnswerClass, u64, FileNow) -> Reaction,
    pub c7: fn(&KeyView, &KeyRef) -> C7,
    pub c4: fn(&KeyView, u32) -> C4,
    pub c4_after: fn(C4Step, &KeyRef) -> C4After,
}
type C0Fn = fn(bool, bool, &KeyView, &str, &[Folder], u64) -> SenderPlan;

/// The crate's own rows.
pub const CLIENT_ROWS: ClientRows = ClientRows {
    key_view: rows::key_view,
    usable: rows::usable,
    make: rows::make,
    c1: rows::c1,
    c1e: rows::c1e,
    retire: rows::retire,
    drop: rows::drop,
    c2: rows::c2,
    c2_write: rows::c2_write,
    prune: rows::prune,
    c0: rows::c0,
    on_answer: rows::on_answer,
    c7: rows::c7,
    c4: rows::c4,
    c4_after: rows::c4_after,
};

// ------------------------------------------------------------------ what is compared, and where

/// One named result of one row, as the MODEL gives it: the count of distinct compared inputs is
/// kept per cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cell {
    ViewNone,
    ViewActive,
    ViewRetiring,
    Usable,
    NotUsable,
    MakeCreate,
    MakeAnswer,
    MakeNoAnswer,
    MakeFailed,
    C1Remember,
    C1Nothing,
    C1eMark,
    C1eNoMark,
    C2Snapshots,
    C2Nothing,
    WriteWrite,
    WriteSkip,
    WriteNothing,
    C0None,
    C0Usable,
    C0NotUsable,
    C0Retiring,
    CaseConfirmed,
    CaseGone,
    CaseOther,
    ForgetConfirmed,
    ForgetOther,
    C7Retire,
    C7C5,
    C7Nothing,
    C5Signs,
    C5Nothing,
    RetireRename,
    RetireNoChange,
    RetireFailed,
    DropRemove,
    DropNoChange,
    DropFailed,
    C4Retire,
    C4C5,
    C4EndZero,
    AfterReadAgain,
    AfterDrop,
    AfterNonzero,
    WriteSlots,
    C0Slots,
    CaseSlots,
    Prune,
    FailedRead,
}

/// Every cell, its name ("row: the model's result") and the searches that compare it at least
/// once: 1 to 9 as in the header of `votes_model.rs`, 10 the GitHub rows, 11 one attempt that
/// sends `link` twice. Each search asserts that it reached exactly the cells that name it, so a
/// row no search reaches cannot look like a pass (`every_client_cell_is_compared_somewhere`).
pub const CELLS: [(Cell, &str, &[u8]); 49] = [
    (
        Cell::ViewNone,
        "key_view: None",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::ViewActive,
        "key_view: Active",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::ViewRetiring,
        "key_view: Retiring",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (Cell::Usable, "usable: yes", &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
    (Cell::NotUsable, "usable: no", &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
    (
        Cell::MakeCreate,
        "make: Create",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::MakeAnswer,
        "make: Answer",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::MakeNoAnswer,
        "make: NoAnswer",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::MakeFailed,
        "make: Failed",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::C1Remember,
        "C1: Remember",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (Cell::C1Nothing, "C1: Nothing", &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
    (Cell::C1eMark, "C1e: Mark", &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
    (Cell::C1eNoMark, "C1e: NoMark", &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
    (
        Cell::C2Snapshots,
        "C2: Snapshots",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (Cell::C2Nothing, "C2: Nothing", &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
    (
        Cell::WriteWrite,
        "C2's write: Write",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (Cell::WriteSkip, "C2's write: Skip", &[1, 3, 4, 5, 9]),
    (
        Cell::WriteNothing,
        "C2's write: Nothing",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (Cell::C0None, "C0: none", &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
    (
        Cell::C0Usable,
        "C0: active, usable",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (Cell::C0NotUsable, "C0: active, not usable", &[7]),
    (
        Cell::C0Retiring,
        "C0: retiring",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::CaseConfirmed,
        "answer to a case message: confirmed",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::CaseGone,
        "answer to a case message: 410",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::CaseOther,
        "answer to a case message: anything else",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::ForgetConfirmed,
        "answer to a forget: confirmed",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::ForgetOther,
        "answer to a forget: anything else",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (Cell::C7Retire, "C7: RetireThenC5", &[2, 5, 8, 10, 11]),
    (Cell::C7C5, "C7: C5", &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
    (
        Cell::C7Nothing,
        "C7: Nothing",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::C5Signs,
        "C5's key: signs",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::C5Nothing,
        "C5's key: nothing to sign with",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::RetireRename,
        "retire: Rename",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::RetireNoChange,
        "retire: NoChange",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::RetireFailed,
        "retire: Failed",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::DropRemove,
        "drop: RemoveFolderThenFile",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::DropNoChange,
        "drop: NoChange",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::DropFailed,
        "drop: Failed",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::C4Retire,
        "C4: Retire",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (Cell::C4C5, "C4: C5", &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
    (
        Cell::C4EndZero,
        "C4: EndZero",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::AfterReadAgain,
        "C4 after a step: ReadAgain",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::AfterDrop,
        "C4 after a step: Drop",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::AfterNonzero,
        "C4 after a step: Nonzero",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    ),
    (
        Cell::WriteSlots,
        "C2's write: R44 and E10 files",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::C0Slots,
        "C0: R44 and E10 files",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::CaseSlots,
        "answer to a case message: R44 and E10 files",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::Prune,
        "C2's prune: what may go (K6, R44)",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
    (
        Cell::FailedRead,
        "a failed key read: C0, C2 and its write do nothing (E1, R12)",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9],
    ),
];

// ------------------------------------------------------------------ the memo

/// The comparisons, memoised per input and model result (the rows are pure). `true`: differs.
#[derive(Default)]
struct Memo {
    seen: HashMap<(u8, u128), bool>,
    /// The first difference found: row, input, both results.
    first: Option<String>,
}

thread_local! {
    static MEMO: RefCell<Memo> = RefCell::new(Memo::default());
}

pub fn memo_reset() {
    MEMO.with(|m| *m.borrow_mut() = Memo::default());
}

/// What one search compared: distinct inputs per cell, and the first difference.
pub struct Summary {
    counts: [usize; CELLS.len()],
    pub first: Option<String>,
}

pub fn memo_summary() -> Summary {
    MEMO.with(|m| {
        let m = m.borrow();
        let mut counts = [0; CELLS.len()];
        for &(cell, _) in m.seen.keys() {
            counts[usize::from(cell)] += 1;
        }
        Summary {
            counts,
            first: m.first.clone(),
        }
    })
}

impl Summary {
    pub fn print(&self) {
        // The cells of one row stand together in `CELLS`.
        let mut by_row: Vec<(&str, usize, Vec<String>)> = Vec::new();
        for ((_, name, _), &n) in CELLS.iter().zip(&self.counts) {
            let (row, result) = name.split_once(": ").expect("a cell is `row: result`");
            if by_row.last().map(|r| r.0) != Some(row) {
                by_row.push((row, 0, Vec::new()));
            }
            let last = by_row.last_mut().expect("pushed above");
            last.1 += n;
            last.2.push(format!("{result} {n}"));
        }
        let list: Vec<String> = by_row
            .iter()
            .map(|(row, n, results)| format!("{row} {n} ({})", results.join(", ")))
            .collect();
        eprintln!(
            "[votes model]   the crate's client rows compared, distinct inputs: {}",
            list.join("; ")
        );
        if let Some(d) = &self.first {
            eprintln!("[votes model]   the client's rows differ - {d}");
        }
    }

    /// For search `number`, run to its end on the crate's own rows: no comparison differed - also
    /// none made in a continuation that is no transition of the search (I11's sender run alone) -
    /// and the cells reached are exactly those of `CELLS`.
    pub fn assert_covers(&self, number: u8) {
        assert!(
            self.first.is_none(),
            "{}",
            self.first.clone().unwrap_or_default()
        );
        let wrong: Vec<String> = CELLS
            .iter()
            .zip(&self.counts)
            .filter(|((_, _, searches), &n)| searches.contains(&number) != (n > 0))
            .map(|((_, name, _), n)| format!("{name} ({n} inputs)"))
            .collect();
        assert!(
            wrong.is_empty(),
            "search {number}: `client::CELLS` says otherwise about the rows it compares: {}",
            wrong.join(", ")
        );
    }
}

/// One comparison, unless the memo has it: `key` holds the whole input and the model's result.
/// `compare` gives the input in words, the crate's result and the model's.
fn differs(
    cell: Cell,
    key: u128,
    compare: impl FnOnce() -> (String, Result<String, String>, String),
) -> bool {
    let at = (cell as u8, key);
    if let Some(d) = MEMO.with(|m| m.borrow().seen.get(&at).copied()) {
        return d;
    }
    let (input, krate, model) = compare();
    let krate = krate.unwrap_or_else(|e| format!("{e} (no result the model has)"));
    let d = krate != model;
    MEMO.with(|m| {
        let mut m = m.borrow_mut();
        if d && m.first.is_none() {
            m.first = Some(format!(
                "{}, {input}: the crate gives {krate}, the model {model}",
                CELLS[cell as usize].1
            ));
        }
        m.seen.insert(at, d);
    });
    d
}

/// The violation bit of a step whose rows were compared.
pub fn bit(differs: bool) -> u32 {
    if differs {
        1 << CLIENT
    } else {
        0
    }
}

// ------------------------------------------------------------------ keys

/// The second "now" of every row that takes the clock (the model has none).
const NOW: u64 = super::hubrows::T0;
/// The addresses of intakes A and B.
const INTAKES: [&str; 2] = ["https://intake-a.example", "https://intake-b.example"];

fn seed(g: u8) -> [u8; 32] {
    [g + 1; 32]
}

/// The voter ids of the generations.
fn voters() -> &'static [VoterId; MAX_GENS] {
    static VOTERS: OnceLock<[VoterId; MAX_GENS]> = OnceLock::new();
    VOTERS.get_or_init(|| std::array::from_fn(|g| Key::from_seed(seed(g as u8)).voter()))
}

/// The intake generation g names (`kintake`: bit g set - B).
fn intake_of(g: u8, kintake: u8) -> &'static str {
    INTAKES[usize::from((kintake >> g) & 1)]
}

fn key_ref(g: u8, kintake: u8) -> KeyRef {
    KeyRef {
        voter: voters()[usize::from(g)],
        intake: intake_of(g, kintake).to_string(),
    }
}

/// The generation a key of the crate is, when it is one with the intake that generation names.
fn gen_of(k: &KeyRef, kintake: u8) -> Result<u8, String> {
    let g = voters()
        .iter()
        .position(|v| *v == k.voter)
        .ok_or_else(|| format!("a key the model never made: {k:?}"))? as u8;
    if k.intake != intake_of(g, kintake) {
        return Err(format!("{} with another intake: {}", gname(g), k.intake));
    }
    Ok(g)
}

/// `what(g1)`, or the error of `gen_of`.
fn with_key(what: &str, k: &KeyRef, kintake: u8) -> Result<String, String> {
    Ok(format!("{what}({})", gname(gen_of(k, kintake)?)))
}

/// The key files of one machine as a row meets them.
#[derive(Clone, Copy)]
pub struct Files {
    act: u8,
    ret: u8,
    kintake: u8,
    /// Another run holds `arena.key.lock`.
    locked: bool,
}

impl Files {
    /// A key-state read: both names under the lock.
    pub fn read(h: &Home, kintake: u8) -> Files {
        Files::of(h.act, h.ret, kintake)
    }

    pub fn of(act: u8, ret: u8, kintake: u8) -> Files {
        Files {
            act,
            ret,
            kintake,
            locked: false,
        }
    }

    /// The files as `make`, `retire` and `drop` meet them: the lock may be held.
    pub fn locked(self, locked: bool) -> Files {
        Files { locked, ..self }
    }

    /// The files a run read earlier, from the view it keeps.
    pub fn of_view(view: u8, kintake: u8) -> Files {
        match kv_retiring(view) {
            Some(g) => Files::of(0, g + 1, kintake),
            None => Files::of(view, 0, kintake),
        }
    }

    /// 8 bits.
    fn bits(self) -> u128 {
        u128::from(self.act)
            | u128::from(self.ret) << 2
            | u128::from(self.kintake) << 4
            | u128::from(self.locked) << 7
    }

    fn file(code: u8, kintake: u8) -> FileRead {
        if code == 0 {
            return FileRead::Absent;
        }
        let g = code - 1;
        let hex: String = seed(g).iter().map(|b| format!("{b:02x}")).collect();
        FileRead::Bytes(format!("{hex}\n{}\n", intake_of(g, kintake)).into_bytes())
    }

    /// What the crate reads.
    fn view(self, rows: &ClientRows) -> KeyView {
        (rows.key_view)(
            !self.locked,
            &Files::file(self.ret, self.kintake),
            &Files::file(self.act, self.kintake),
        )
    }

    fn words(self) -> String {
        let file = |code: u8| match code {
            0 => "no file".to_string(),
            c => format!(
                "{} of intake {}",
                gname(c - 1),
                intake_name((self.kintake >> (c - 1)) & 1)
            ),
        };
        format!(
            "arena.key: {}, arena.key.retiring: {}{}",
            file(self.act),
            file(self.ret),
            if self.locked { ", the lock held" } else { "" }
        )
    }
}

fn intake_name(intake: u8) -> &'static str {
    ["A", "B"][usize::from(intake)]
}

/// `1 + g`, or 0 for none.
fn code(g: Option<u8>) -> u128 {
    u128::from(g.map_or(0, |g| g + 1))
}

/// `what(g1)`, or `none`.
fn word(what: &str, g: Option<u8>, none: &str) -> String {
    g.map_or_else(|| none.to_string(), |g| format!("{what}({})", gname(g)))
}

// ------------------------------------------------------------------ the rows, one by one

/// A key-state read; `view`: the model's (`key_view` of `votes_model.rs`).
pub fn read(rows: &ClientRows, f: Files, view: u8) -> bool {
    let cell = match view {
        0 => Cell::ViewNone,
        v if kv_active(v).is_some() => Cell::ViewActive,
        _ => Cell::ViewRetiring,
    };
    differs(cell, f.bits() | u128::from(view) << 8, || {
        let krate = match f.view(rows) {
            KeyView::None => Ok("None".to_string()),
            KeyView::Active(k) => with_key("Active", &k, f.kintake),
            KeyView::Retiring(k) => with_key("Retiring", &k, f.kintake),
            v => Err(format!("{v:?}")),
        };
        let model = match kv_active(view) {
            Some(g) => format!("Active({})", gname(g)),
            None => word("Retiring", kv_retiring(view), "None"),
        };
        (f.words(), krate, model)
    })
}

/// "usable" (section 1) for a run configured for intake `run`; `key`: the model's usable key.
pub fn usable(rows: &ClientRows, f: Files, run: u8, key: Option<u8>) -> bool {
    let cell = if key.is_some() {
        Cell::Usable
    } else {
        Cell::NotUsable
    };
    let at = f.bits() | u128::from(run) << 8 | code(key) << 9;
    differs(cell, at, || {
        let view = f.view(rows);
        let krate = match (rows.usable)(&view, INTAKES[usize::from(run)]) {
            Some(k) => with_key("Usable", k, f.kintake),
            None => Ok("NotUsable".to_string()),
        };
        let input = format!("{}, run of intake {}", f.words(), intake_name(run));
        (input, krate, word("Usable", key, "NotUsable"))
    })
}

/// What the model's `make` did.
#[derive(Clone, Copy)]
pub enum Made {
    /// It created `arena.key` (or would, but for the model's bound on generations).
    Create,
    /// A key file was there: it answers with the active key there is, if any.
    Answer(Option<u8>),
    /// The lock was held.
    Failed,
}

/// `make` (section 4).
pub fn make(rows: &ClientRows, f: Files, made: Made) -> bool {
    let (cell, n, model) = match made {
        Made::Create => (Cell::MakeCreate, 0, "Create".to_string()),
        Made::Answer(Some(g)) => (
            Cell::MakeAnswer,
            1 + u128::from(g),
            format!("Answer({})", gname(g)),
        ),
        Made::Answer(None) => (Cell::MakeNoAnswer, 4, "NoAnswer".to_string()),
        Made::Failed => (Cell::MakeFailed, 5, "Failed".to_string()),
    };
    differs(cell, f.bits() | n << 8, || {
        let krate = match (rows.make)(&f.view(rows)) {
            Make::Create => Ok("Create".to_string()),
            Make::Answer(k) => with_key("Answer", &k, f.kintake),
            Make::NoAnswer => Ok("NoAnswer".to_string()),
            Make::Failed => Ok("Failed".to_string()),
        };
        (f.words(), krate, model)
    })
}

/// C1 in a run of intake `run` for the key `make` answered with; `remembered`: the model's.
pub fn c1(
    rows: &ClientRows,
    answered: Option<u8>,
    kintake: u8,
    run: u8,
    remembered: Option<u8>,
) -> bool {
    let cell = if remembered.is_some() {
        Cell::C1Remember
    } else {
        Cell::C1Nothing
    };
    let at =
        u128::from(kintake) | code(answered) << 3 | u128::from(run) << 5 | code(remembered) << 6;
    differs(cell, at, || {
        let k = answered.map(|g| key_ref(g, kintake));
        let krate = match (rows.c1)(k.as_ref(), INTAKES[usize::from(run)]) {
            C1::Remember(k) => with_key("Remember", &k, kintake),
            C1::Nothing => Ok("Nothing".to_string()),
        };
        let input = format!(
            "`make` answered {}, run of intake {}",
            match answered {
                None => "nothing".to_string(),
                Some(g) => format!("{} of intake {}", gname(g), intake_name((kintake >> g) & 1)),
            },
            intake_name(run)
        );
        (input, krate, word("Remember", remembered, "Nothing"))
    })
}

/// C1e: `remembered` at the start, the files at the end; `mark`: the key the model marks with.
pub fn c1e(rows: &ClientRows, f: Files, remembered: Option<u8>, mark: Option<u8>) -> bool {
    let cell = if mark.is_some() {
        Cell::C1eMark
    } else {
        Cell::C1eNoMark
    };
    let at = f.bits() | code(remembered) << 8 | code(mark) << 10;
    differs(cell, at, || {
        let k = remembered.map(|g| key_ref(g, f.kintake));
        let krate = match (rows.c1e)(k.as_ref(), &f.view(rows)) {
            C1e::Mark(k) => with_key("Mark", &k, f.kintake),
            C1e::NoMark => Ok("NoMark".to_string()),
        };
        let input = format!(
            "remembered {}, {}",
            word("", remembered, "nothing"),
            f.words()
        );
        (input, krate, word("Mark", mark, "NoMark"))
    })
}

/// C2's read in a run of intake `run`; `key`: the key under which the model makes snapshots.
pub fn c2(rows: &ClientRows, f: Files, run: u8, key: Option<u8>) -> bool {
    let cell = if key.is_some() {
        Cell::C2Snapshots
    } else {
        Cell::C2Nothing
    };
    let at = f.bits() | u128::from(run) << 8 | code(key) << 9;
    let base = differs(cell, at, || {
        let krate = match (rows.c2)(&f.view(rows), INTAKES[usize::from(run)]) {
            C2::Snapshots(k) => with_key("Snapshots", &k, f.kintake),
            C2::Nothing => Ok("Nothing".to_string()),
            C2::Failed => Err("Failed".to_string()),
        };
        let input = format!("{}, run of intake {}", f.words(), intake_name(run));
        (input, krate, word("Snapshots", key, "Nothing"))
    });
    let run_intake = INTAKES[usize::from(run)];
    base | failed_reads(rows, f, ("C2", 0, at), "Failed", |view| {
        format!("{:?}", (rows.c2)(view, run_intake))
    })
}

/// A row of a step on a key read that failed in place of the model's read - the lock not got (E1),
/// `arena.key` holding no key, `arena.key.retiring` that cannot be read (R12): the step does
/// nothing (`expect`). `at`: the step's own key in the memo.
fn failed_reads(
    rows: &ClientRows,
    f: Files,
    (row, n, at): (&str, u8, u128),
    expect: &str,
    krate: impl Fn(&KeyView) -> String,
) -> bool {
    let (ret, act) = (Files::file(f.ret, f.kintake), Files::file(f.act, f.kintake));
    let no_key = FileRead::Bytes(b"no key\n".to_vec());
    // the file read first holds no key (R12)
    let no_key = if f.ret != 0 {
        let view = (rows.key_view)(true, &no_key, &act);
        ("arena.key.retiring holds no key", view)
    } else {
        (
            "arena.key holds no key",
            (rows.key_view)(true, &ret, &no_key),
        )
    };
    let views = [
        ("the lock not got", (rows.key_view)(false, &ret, &act)),
        no_key,
        (
            "arena.key.retiring cannot be read",
            (rows.key_view)(true, &FileRead::Unreadable, &act),
        ),
    ];
    let mut d = false;
    for (kind, (what, view)) in views.into_iter().enumerate() {
        let key = at | u128::from(n) << 120 | (kind as u128) << 124;
        d |= differs(Cell::FailedRead, key, || {
            let input = format!("{row}, {}, {what}", f.words());
            (input, Ok(krate(&view)), expect.to_string())
        });
    }
    d
}

/// C2 for the case: the files as the run read them (the model writes in a later step), whether
/// there is a snapshot, and what is there of its file. `written`: the model wrote the file, or
/// found one; `None`: the model does nothing.
pub fn c2_write(
    rows: &ClientRows,
    f: Files,
    run: u8,
    snapshot: bool,
    file: FileNow,
    written: Option<bool>,
) -> bool {
    let (cell, n, model) = match written {
        Some(true) => (Cell::WriteWrite, 0, "Write"),
        Some(false) => (Cell::WriteSkip, 1, "Skip"),
        None => (Cell::WriteNothing, 2, "Nothing"),
    };
    let at = f.bits()
        | u128::from(run) << 8
        | u128::from(snapshot) << 9
        | slot_code(file.queued) << 10
        | slot_code(file.ok) << 12
        | n << 14;
    let base = differs(cell, at, || {
        let run_intake = INTAKES[usize::from(run)];
        let krate = (rows.c2_write)(&f.view(rows), run_intake, snapshot, file);
        let input = format!(
            "{}, run of intake {}, snapshot {snapshot}, {file:?}",
            f.words(),
            intake_name(run)
        );
        (input, Ok(format!("{krate:?}")), model.to_string())
    });
    let run_intake = INTAKES[usize::from(run)];
    let failed = failed_reads(rows, f, ("C2's write", 1, at), "Failed", |view| {
        format!("{:?}", (rows.c2_write)(view, run_intake, snapshot, file))
    });
    base | failed | written.is_some_and(|w| write_slots(rows, f, run, snapshot, file, w))
}

/// A file of the model as the crate reads it (R44): a message, or nothing.
pub fn file_now(queued: bool, ok: bool) -> FileNow {
    let slot = |there: bool| if there { Slot::Message } else { Slot::Absent };
    FileNow {
        queued: slot(queued),
        ok: slot(ok),
    }
}

fn slot_code(s: Slot) -> u128 {
    match s {
        Slot::Absent => 0,
        Slot::Unreadable => 1,
        Slot::NoMessage => 2,
        Slot::Message => 3,
    }
}

/// C2's write where the model writes (or finds its file), on the files R44 and E10 put beside the
/// model's: an `.ok` or a queued file that cannot be read - Skip, nothing unread is taken for
/// absent; the pair of E10 - the queued copy goes; a file that holds no message where the model
/// has none - the model's own result (it has no authority, and it is replaced).
fn write_slots(
    rows: &ClientRows,
    f: Files,
    run: u8,
    snapshot: bool,
    file: FileNow,
    written: bool,
) -> bool {
    let model = if written { "Write" } else { "Skip" };
    let mut variants = vec![
        (file.queued, Slot::Unreadable, "Skip"),
        (Slot::Unreadable, file.ok, "Skip"),
        (Slot::Message, Slot::Message, "RemoveQueued"),
    ];
    if file.queued == Slot::Absent {
        variants.push((Slot::NoMessage, file.ok, model));
    }
    if file.ok == Slot::Absent {
        variants.push((file.queued, Slot::NoMessage, model));
    }
    let mut d = false;
    for (queued, ok, expect) in variants {
        let now = FileNow { queued, ok };
        let at = f.bits()
            | u128::from(run) << 8
            | u128::from(snapshot) << 9
            | slot_code(queued) << 10
            | slot_code(ok) << 12
            | u128::from(written) << 14;
        d |= differs(Cell::WriteSlots, at, || {
            let run_intake = INTAKES[usize::from(run)];
            let krate = (rows.c2_write)(&f.view(rows), run_intake, snapshot, now);
            let input = format!(
                "{}, run of intake {}, snapshot {snapshot}, {now:?}",
                f.words(),
                intake_name(run)
            );
            (input, Ok(format!("{krate:?}")), expect.to_string())
        });
    }
    d
}

/// A name no message of the model has (theirs repeat one byte).
fn synthetic_name() -> Name {
    let mut b = [0xee; 32];
    b[0] = 0;
    Name(b)
}

/// The tokens of a case-form snapshot.
fn tokens(m: &CaseMessage) -> Option<&BTreeSet<c3_votes::Token>> {
    match m.content() {
        CaseContent::Seen { seen, .. } => Some(seen),
        CaseContent::Over => None,
    }
}

/// C2's prune when the model queues `new_pl` for generation g: the files of g's folder as the
/// model has them after that write, each read as its message, and beside them an acknowledged
/// snapshot of the new one's tokens but its last - alone (K6: it may go), with a file of its name
/// listed (R44: it stays), and as a file that holds no message (it stays). The model's own rule is
/// the damage step "any one `.ok` may go"; what may go is read here from K6 and R44.
pub fn prune(cfg: &Cfg, it: &Interner, folder: &[u16; CAP], g: u8, new_pl: u16) -> bool {
    let rows = &cfg.client_rows;
    let new = super::case_message(cfg, new_pl);
    let own: Vec<u16> = folder
        .iter()
        .copied()
        .filter(|&e| e != 0 && it.get(e & 0xff).0 == g)
        .collect();
    let entries: Vec<PruneEntry> = own
        .iter()
        .map(|&e| PruneEntry {
            file: file_name(e),
            message: Some(super::case_message(cfg, it.get(e & 0xff).1)),
        })
        .collect();
    // K6 with R44: an acknowledged snapshot of the case whose tokens are a strict subset of the
    // new one's, while no file of its name is listed
    let may_go = |entries: &[PruneEntry]| -> BTreeSet<String> {
        let Some(new_seen) = tokens(&new) else {
            return BTreeSet::new();
        };
        let listed: BTreeSet<&str> = entries.iter().map(|f| f.file.as_str()).collect();
        entries
            .iter()
            .filter(|f| {
                f.file
                    .strip_suffix(rows::OK_SUFFIX)
                    .is_some_and(|stem| !listed.contains(stem))
            })
            .filter(|f| {
                f.message
                    .as_ref()
                    .and_then(tokens)
                    .is_some_and(|seen| seen.len() < new_seen.len() && seen.is_subset(new_seen))
            })
            .map(|f| f.file.clone())
            .collect()
    };
    let older = tokens(&new).filter(|t| t.len() >= 2).map(|t| {
        let mut fewer = t.clone();
        fewer.pop_last();
        let CaseContent::Seen { outcome, .. } = new.content() else {
            unreachable!("tokens of the case form")
        };
        CaseMessage::seen(
            new.case(),
            new.rules(),
            fewer,
            outcome.clone(),
            &super::adapter::limits(cfg.over_bound),
        )
        .expect("fewer tokens of a snapshot the crate built")
    });
    let synthetic = synthetic_name().to_hex();
    let mut variants: Vec<(u8, Vec<PruneEntry>)> = vec![(0, entries.clone())];
    if let Some(older) = older {
        let ok = PruneEntry {
            file: format!("{synthetic}{}", rows::OK_SUFFIX),
            message: Some(older),
        };
        let mut alone = entries.clone();
        alone.push(ok.clone());
        let mut beside = alone.clone();
        beside.push(PruneEntry {
            file: synthetic.clone(),
            message: None,
        });
        let mut unread = entries.clone();
        unread.push(PruneEntry {
            message: None,
            ..ok
        });
        variants.extend([(1, alone), (2, beside), (3, unread)]);
    }
    let mut d = false;
    for (kind, entries) in variants {
        let at = own.iter().fold(0u128, |acc, &e| acc << 9 | u128::from(e))
            | u128::from(new_pl) << 54
            | u128::from(g) << 70
            | u128::from(kind) << 73;
        d |= differs(Cell::Prune, at, || {
            let name_of = |f: &str| match own.iter().find(|&&e| file_name(e) == f) {
                Some(&e) => entry_words(it, e),
                None if f.ends_with(rows::OK_SUFFIX) => "the older .ok".to_string(),
                None => "the queued file of its name".to_string(),
            };
            let words = |set: BTreeSet<String>| {
                let v: Vec<String> = set.iter().map(|f| name_of(f)).collect();
                format!("[{}]", v.join(" "))
            };
            let listed: Vec<String> = entries
                .iter()
                .map(|f| match &f.message {
                    Some(_) => name_of(&f.file),
                    None => format!("{} (no message)", name_of(&f.file)),
                })
                .collect();
            let input = format!(
                "the new snapshot of {} beside [{}]",
                gname(g),
                listed.join(" ")
            );
            let krate = words((rows.prune)(&new, &entries));
            (input, Ok(krate), words(may_go(&entries)))
        });
    }
    d
}

/// What a sender does: which of the folder's entries stay and which are POSTed (a bit per slot),
/// and the key C5 is tried for.
#[derive(Clone, Copy, PartialEq, Eq)]
struct SenderDoes {
    kept: u8,
    sent: u8,
    c5: Option<u8>,
}

impl SenderDoes {
    /// Read from the steps the model offers for one sender start of slot p on machine m: one per
    /// message it POSTs (a run that sends several is several runs), or one without a POST, or
    /// none - the model's sender does nothing.
    fn of_model(s: &State, m: usize, p: usize, steps: &[(Step, State, u32)]) -> SenderDoes {
        let folder = &s.home[m].folder;
        let slots = |there: &dyn Fn(u16) -> bool| {
            (0..CAP).fold(0u8, |acc, i| {
                acc | u8::from(folder[i] != 0 && there(folder[i])) << i
            })
        };
        let mut does = SenderDoes {
            kept: slots(&|_| true),
            sent: 0,
            c5: None,
        };
        for (i, (_, t, _)) in steps.iter().enumerate() {
            let kept = slots(&|e| t.home[m].folder.contains(&e));
            assert!(
                i == 0 || kept == does.kept,
                "adapter: the steps of one sender start leave different folders"
            );
            does.kept = kept;
            match t.procs[p].pc {
                PC_WAIT => does.sent |= slots(&|e| e == t.procs[p].req),
                PC5_POST => does.c5 = kv_retiring(key_view(&s.home[m])),
                _ => {}
            }
        }
        does
    }

    /// Read from the crate's plan; every item of the plan must name something that is listed.
    fn of_plan(
        plan: &SenderPlan,
        it: &Interner,
        folder: &[u16; CAP],
        kintake: u8,
    ) -> Result<SenderDoes, String> {
        if plan.failed {
            return Err("a failed read".to_string());
        }
        let mut does = SenderDoes {
            kept: 0,
            sent: 0,
            c5: None,
        };
        let (mut files, mut folders) = (0, Vec::new());
        for (i, &e) in folder.iter().enumerate().filter(|&(_, &e)| e != 0) {
            let at = (folder_name(it, e), file_name(e));
            let gone = plan.remove_files.contains(&at);
            files += usize::from(gone);
            if plan.remove_folders.contains(&at.0) {
                if !folders.contains(&at.0) {
                    folders.push(at.0.clone());
                }
            } else if !gone {
                does.kept |= 1 << i;
            }
            if plan.send.contains(&at) {
                does.sent |= 1 << i;
            }
        }
        if files != plan.remove_files.len()
            || folders.len() != plan.remove_folders.len()
            || does.sent.count_ones() as usize != plan.send.len()
        {
            return Err(format!("a plan that names what is not listed: {plan:?}"));
        }
        does.c5 = plan.c5.as_ref().map(|k| gen_of(k, kintake)).transpose()?;
        Ok(does)
    }

    fn words(self, it: &Interner, folder: &[u16; CAP]) -> String {
        let list = |mask: u8| {
            let v: Vec<String> = (0..CAP)
                .filter(|&i| folder[i] != 0 && (mask >> i) & 1 == 1)
                .map(|i| entry_words(it, folder[i]))
                .collect();
            if v.is_empty() {
                "nothing".to_string()
            } else {
                v.join(" ")
            }
        };
        format!(
            "[removes {}; sends {}; C5 {}]",
            list(!self.kept),
            list(self.sent),
            word("for ", self.c5, "no")
        )
    }
}

fn folder_name(it: &Interner, e: u16) -> String {
    voters()[usize::from(it.get(e & 0xff).0)].to_hex()
}

/// The name of message `id`: the id in every byte (names of two messages differ).
fn name(e: u16) -> Name {
    Name([(e & 0xff) as u8; 32])
}

fn file_name(e: u16) -> String {
    let ok = if e & OK != 0 { ".ok" } else { "" };
    format!("{}{ok}", name(e).to_hex())
}

/// `g1/m3` or `g1/m3.ok`.
fn entry_words(it: &Interner, e: u16) -> String {
    format!(
        "{}/m{}{}",
        gname(it.get(e & 0xff).0),
        e & 0xff,
        if e & OK != 0 { ".ok" } else { "" }
    )
}

/// The folders under `arena-msg/`: one per voter that has an entry.
fn listing(it: &Interner, folder: &[u16; CAP]) -> Vec<Folder> {
    let mut out: Vec<Folder> = Vec::new();
    for &e in folder.iter().filter(|&&e| e != 0) {
        let at = folder_name(it, e);
        let file = (
            file_name(e),
            Listed::Message {
                name: name(e),
                ok: e & OK != 0,
                due: NOW,
            },
        );
        match out.iter_mut().find(|f| f.name == at) {
            Some(f) => f.files.push(file),
            None => out.push(Folder {
                name: at,
                files: vec![file],
            }),
        }
    }
    out
}

/// C0 for an allowed run of intake `run` in slot p that got the try-lock: `steps` are what the
/// model offers for this start (none: it does nothing).
pub fn c0(
    cfg: &Cfg,
    it: &Interner,
    s: &State,
    p: usize,
    run: u8,
    steps: &[(Step, State, u32)],
) -> bool {
    let rows = &cfg.client_rows;
    let m = super::mach(p);
    let folder = &s.home[m].folder;
    let f = Files::read(&s.home[m], s.kintake);
    let model = SenderDoes::of_model(s, m, p, steps);
    let view = key_view(&s.home[m]);
    let read = read(rows, f, view);
    let cell = match (kv_active(view), kv_retiring(view)) {
        (Some(g), _) if (s.kintake >> g) & 1 == run => Cell::C0Usable,
        (Some(_), _) => Cell::C0NotUsable,
        (_, Some(_)) => Cell::C0Retiring,
        _ => Cell::C0None,
    };
    // 54 bits of the folder, 8 of the files, 1, 6, 6, 2.
    let at = folder
        .iter()
        .fold(0u128, |acc, &e| acc << 9 | u128::from(e))
        << 23
        | f.bits() << 15
        | u128::from(run) << 14
        | u128::from(model.kept) << 8
        | u128::from(model.sent) << 2
        | code(model.c5);
    let base = read
        | differs(cell, at, || {
            let run_intake = INTAKES[usize::from(run)];
            let plan = (rows.c0)(
                true,
                true,
                &f.view(rows),
                run_intake,
                &listing(it, folder),
                NOW,
            );
            let krate = SenderDoes::of_plan(&plan, it, folder, s.kintake);
            let held: Vec<String> = folder
                .iter()
                .filter(|&&e| e != 0)
                .map(|&e| entry_words(it, e))
                .collect();
            let input = format!(
                "{}, run of intake {}, arena-msg/: [{}]",
                f.words(),
                intake_name(run),
                held.join(" ")
            );
            let words = |d: SenderDoes| d.words(it, folder);
            (input, krate.map(words), words(model))
        });
    let listed = listing(it, folder);
    let run_intake = INTAKES[usize::from(run)];
    let failed = failed_reads(rows, f, ("C0", 2, at), "a failed plan: nothing", |view| {
        let plan = (rows.c0)(true, true, view, run_intake, &listed, NOW);
        let nothing = SenderPlan {
            failed: true,
            ..SenderPlan::default()
        };
        if plan == nothing {
            "a failed plan: nothing".to_string()
        } else {
            format!("{plan:?}")
        }
    });
    match (cell, kv_active(view)) {
        (Cell::C0Usable, Some(g)) => {
            let at_run = (rows, it, f, run);
            base | failed | c0_slots(at_run, folder, g, model, at)
        }
        _ => base | failed,
    }
}

/// What C0 does to one listed file: it is gone (removed, or its folder), it is sent.
type Fate = (bool, bool);

/// C0 under a usable key on the files R44 and E10 put beside the model's, one own entry at a time:
/// it cannot be read (neither sent nor removed); it holds no message (removed, K5); its pair is
/// there (E10: the queued copy goes, unsent); its `.ok` cannot be read (the queued copy is neither
/// sent nor removed); its `.ok` holds no message (that `.ok` goes, the queued copy as the model
/// has it). Every other entry: as the model has it.
fn c0_slots(
    (rows, it, f, run): (&ClientRows, &Interner, Files, u8),
    folder: &[u16; CAP],
    g: u8,
    model: SenderDoes,
    at: u128,
) -> bool {
    let fate_of = |j: usize| -> Fate { (model.kept >> j & 1 == 0, model.sent >> j & 1 == 1) };
    let message = |e: u16| Listed::Message {
        name: name(e),
        ok: e & OK != 0,
        due: NOW,
    };
    let mut d = false;
    for (i, &e) in folder.iter().enumerate() {
        if e == 0 || it.get(e & 0xff).0 != g {
            continue;
        }
        let pair = e ^ OK;
        // what entry i is listed as and its fate, and the entry put beside it with its fate
        type Kind = (u8, Listed, Fate, Option<(Listed, Fate)>);
        let mut kinds: Vec<Kind> = vec![
            (0, Listed::Unreadable, (false, false), None),
            (1, Listed::NoMessage, (true, false), None),
        ];
        if e & OK == 0 {
            kinds.push((
                2,
                message(e),
                (true, false),
                Some((message(pair), (false, false))),
            ));
            let unread = Some((Listed::Unreadable, (false, false)));
            kinds.push((3, message(e), (false, false), unread));
            let none = Some((Listed::NoMessage, (true, false)));
            kinds.push((4, message(e), fate_of(i), none));
        } else {
            kinds.push((
                2,
                message(e),
                fate_of(i),
                Some((message(pair), (true, false))),
            ));
        }
        for (kind, listed_as, fate_i, beside) in kinds {
            let key = at | (i as u128) << 80 | u128::from(kind) << 84;
            d |= differs(Cell::C0Slots, key, || {
                let own = folder_name(it, e);
                let mut listing = listing(it, folder);
                let files = &mut listing
                    .iter_mut()
                    .find(|x| x.name == own)
                    .expect("the folder of a listed entry")
                    .files;
                let mine = file_name(e);
                files
                    .iter_mut()
                    .find(|(n, _)| *n == mine)
                    .expect("a listed entry")
                    .1 = listed_as.clone();
                // (the entry, its folder and file, the fate the model and R44 give it)
                let mut expected: Vec<(u16, String, String, Fate)> = Vec::new();
                for (j, &x) in folder.iter().enumerate().filter(|&(_, &x)| x != 0) {
                    let fate = if j == i { fate_i } else { fate_of(j) };
                    expected.push((x, folder_name(it, x), file_name(x), fate));
                }
                let mut said = vec![format!("{}: {listed_as:?}", entry_words(it, e))];
                if let Some((l, fate)) = &beside {
                    files.push((file_name(pair), l.clone()));
                    expected.push((pair, own.clone(), file_name(pair), *fate));
                    said.push(format!("beside it {}: {l:?}", entry_words(it, pair)));
                }
                let plan = (rows.c0)(
                    true,
                    true,
                    &f.view(rows),
                    INTAKES[usize::from(run)],
                    &listing,
                    NOW,
                );
                let words = |of: &dyn Fn(&str, &str, Fate) -> Fate| {
                    let v: Vec<String> = expected
                        .iter()
                        .map(|(x, dir, file, fate)| {
                            let (gone, sent) = of(dir, file, *fate);
                            format!(
                                "{}: {}{}",
                                entry_words(it, *x),
                                if gone { "gone" } else { "kept" },
                                if sent { ", sent" } else { "" }
                            )
                        })
                        .collect();
                    format!("[{}]", v.join("; "))
                };
                let krate = if plan.failed || plan.c5.is_some() {
                    Err(format!("{plan:?}"))
                } else {
                    Ok(words(&|dir, file, _| {
                        let at = (dir.to_string(), file.to_string());
                        let gone =
                            plan.remove_files.contains(&at) || plan.remove_folders.contains(dir);
                        (gone, plan.send.contains(&at))
                    }))
                };
                let input = format!(
                    "{}, run of intake {}, {}",
                    f.words(),
                    intake_name(run),
                    said.join(", ")
                );
                (input, krate, words(&|_, _, fate| fate))
            });
        }
    }
    d
}

/// The answer a run holds, as section 7's table sorts it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heard {
    Confirmed,
    Gone,
    /// No answer, a lost one, or a `200` that is not confirmed.
    Other,
}

/// Section 7's table, the column of a case message signed with generation k: `renamed` - the
/// model renamed the file to `.ok`; `c7` - it goes on with C7 for k.
pub fn answer_case(
    rows: &ClientRows,
    (k, kintake): (u8, u8),
    heard: Heard,
    file: FileNow,
    renamed: bool,
    c7: bool,
) -> bool {
    let cell = match heard {
        Heard::Confirmed => Cell::CaseConfirmed,
        Heard::Gone => Cell::CaseGone,
        Heard::Other => Cell::CaseOther,
    };
    let at = u128::from(k)
        | u128::from(kintake) << 2
        | (heard as u128) << 5
        | slot_code(file.queued) << 7
        | slot_code(file.ok) << 9
        | u128::from(renamed) << 11
        | u128::from(c7) << 12;
    let base = differs(cell, at, || {
        let class = match heard {
            Heard::Confirmed => AnswerClass::Confirmed(Confirmed::Case(CaseAnswer::Counts)),
            Heard::Gone => AnswerClass::Gone,
            Heard::Other => AnswerClass::Other,
        };
        let sent = Sent::Case(key_ref(k, kintake));
        let krate = reaction_words(&(rows.on_answer)(&sent, &class, NOW, file), kintake);
        let model = format!(
            "[file {}, key {}, exit unchanged]",
            if renamed { "RenameOk" } else { "Keep" },
            word("C7", c7.then_some(k), "unchanged")
        );
        (
            format!("signed with {}, {heard:?}, {file:?}", gname(k)),
            krate,
            model,
        )
    });
    base | case_slots(rows, (k, kintake), heard, file, (renamed, c7))
}

/// Section 7's case column on the files R44 and E10 put beside the model's: an `.ok` or a queued
/// file that cannot be read - no file changes; the pair of E10 - the queued copy goes; a file that
/// holds no message where the model has none - the model's own result. The keys: as the model has
/// them, whatever became of the file.
fn case_slots(
    rows: &ClientRows,
    (k, kintake): (u8, u8),
    heard: Heard,
    file: FileNow,
    (renamed, c7): (bool, bool),
) -> bool {
    let model_file = if renamed { "RenameOk" } else { "Keep" };
    let mut variants = vec![
        (file.queued, Slot::Unreadable, "Keep"),
        (Slot::Unreadable, file.ok, "Keep"),
        (Slot::Message, Slot::Message, "RemoveQueued"),
    ];
    if file.ok == Slot::Absent {
        variants.push((file.queued, Slot::NoMessage, model_file));
    }
    if file.queued == Slot::Absent {
        variants.push((Slot::NoMessage, file.ok, model_file));
    }
    let mut d = false;
    for (queued, ok, expect) in variants {
        let now = FileNow { queued, ok };
        let at = u128::from(k)
            | u128::from(kintake) << 2
            | (heard as u128) << 5
            | slot_code(queued) << 7
            | slot_code(ok) << 9
            | u128::from(renamed) << 11
            | u128::from(c7) << 12;
        d |= differs(Cell::CaseSlots, at, || {
            let class = match heard {
                Heard::Confirmed => AnswerClass::Confirmed(Confirmed::Case(CaseAnswer::Counts)),
                Heard::Gone => AnswerClass::Gone,
                Heard::Other => AnswerClass::Other,
            };
            let sent = Sent::Case(key_ref(k, kintake));
            let krate = reaction_words(&(rows.on_answer)(&sent, &class, NOW, now), kintake);
            let model = format!(
                "[file {expect}, key {}, exit unchanged]",
                word("C7", c7.then_some(k), "unchanged")
            );
            (
                format!("signed with {}, {heard:?}, {now:?}", gname(k)),
                krate,
                model,
            )
        });
    }
    d
}

/// Section 7's table, the column of a `forget` signed with generation k, sent by C4 or by a
/// sender (C7's `forget` is a sender's). `drops`: the model goes on with `drop(k)`; else the run
/// ended - a C4 nonzero.
pub fn answer_forget(
    rows: &ClientRows,
    (k, kintake): (u8, u8),
    heard: Heard,
    c4: bool,
    drops: bool,
) -> bool {
    let cell = if heard == Heard::Confirmed {
        Cell::ForgetConfirmed
    } else {
        Cell::ForgetOther
    };
    let at = u128::from(k)
        | u128::from(kintake) << 2
        | (heard as u128) << 5
        | u128::from(c4) << 7
        | u128::from(drops) << 8;
    let table = differs(cell, at, || {
        let class = match heard {
            Heard::Confirmed => AnswerClass::Confirmed(Confirmed::Forget { deleted: 1 }),
            Heard::Gone => AnswerClass::Gone,
            Heard::Other => AnswerClass::Other,
        };
        let by = if c4 { By::C4 } else { By::Sender };
        let sent = Sent::Forget(key_ref(k, kintake), by);
        let got = (rows.on_answer)(&sent, &class, NOW, FileNow::default());
        let model = format!(
            "[no message file, key {}, exit {}]",
            word("Drop", drops.then_some(k), "unchanged"),
            if c4 && !drops { "Nonzero" } else { "unchanged" }
        );
        let input = format!("`forget` of {} by {by:?}, {heard:?}", gname(k));
        (input, reaction_words(&got, kintake), model)
    });
    let step = C4Step::Forget {
        confirmed: heard == Heard::Confirmed,
    };
    let next = if drops { After::Drop } else { After::Nonzero };
    table | (c4 && c4_after(rows, step, (k, kintake), next))
}

fn reaction_words(r: &Reaction, kintake: u8) -> Result<String, String> {
    let file = match r.file {
        None => "no message file".to_string(),
        Some(FileStep::RenameOk) => "file RenameOk".to_string(),
        Some(FileStep::Keep) => "file Keep".to_string(),
        // E10, which the adapter puts beside the model's files
        Some(FileStep::RemoveQueued) => "file RemoveQueued".to_string(),
        Some(f) => return Err(format!("{f:?}")),
    };
    let key = match &r.key {
        None => "unchanged".to_string(),
        Some(KeyStep::C7(k)) => with_key("C7", k, kintake)?,
        Some(KeyStep::Drop(k)) => with_key("Drop", k, kintake)?,
    };
    let exit = match r.exit {
        None => "unchanged",
        Some(Exit::Nonzero) => "Nonzero",
    };
    Ok(format!("[{file}, key {key}, exit {exit}]"))
}

/// C7 for generation j. `next`: the model's - 0 nothing, 1 `retire` then C5, 2 C5, 3 (an earlier
/// rule, planted) it renamed what `arena.key` held, then C5 - for the key `x`.
pub fn c7(rows: &ClientRows, f: Files, j: u8, next: u8, x: Option<u8>) -> bool {
    let cell = match next {
        0 => Cell::C7Nothing,
        2 => Cell::C7C5,
        _ => Cell::C7Retire,
    };
    let at = f.bits() | u128::from(j) << 8 | u128::from(next) << 10 | code(x) << 12;
    differs(cell, at, || {
        let krate = match (rows.c7)(&f.view(rows), &key_ref(j, f.kintake)) {
            C7::RetireThenC5(k) => with_key("RetireThenC5", &k, f.kintake),
            C7::C5(k) => with_key("C5", &k, f.kintake),
            C7::Nothing => Ok("Nothing".to_string()),
            C7::Failed => Err("Failed".to_string()),
        };
        let model = match next {
            0 => "Nothing".to_string(),
            2 => word("C5", x, "?"),
            _ => word("RetireThenC5", x, "?"),
        };
        (format!("410 to {}, {}", gname(j), f.words()), krate, model)
    })
}

/// The key C5 signs with, read at the POST (`signed`: the model's; `None` - there is no retiring
/// file and nothing is signed): C4's round on that read, or the sender's plan on it.
pub fn c5_key(rows: &ClientRows, f: Files, c4: bool, signed: Option<u8>) -> bool {
    let cell = if signed.is_some() {
        Cell::C5Signs
    } else {
        Cell::C5Nothing
    };
    let at = f.bits() | u128::from(c4) << 8 | code(signed) << 9;
    differs(cell, at, || {
        let view = f.view(rows);
        let key = if c4 {
            let c5 = |round| match (rows.c4)(&view, round) {
                C4::C5(k) => Some(k),
                _ => None,
            };
            if c5(1) != c5(MAX_ROUNDS) {
                return (
                    f.words(),
                    Err("not one answer in every round".into()),
                    "one".into(),
                );
            }
            c5(1)
        } else {
            (rows.c0)(true, true, &view, INTAKES[0], &[], NOW).c5
        };
        let krate = match key {
            Some(k) => with_key("signs", &k, f.kintake),
            None => Ok("nothing".to_string()),
        };
        let input = format!("{} of {}", if c4 { "C4" } else { "a sender" }, f.words());
        (input, krate, word("signs", signed, "nothing"))
    })
}

/// What an operation on the key files did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    /// Its condition held.
    Done,
    /// The condition does not hold: nothing changed.
    NoChange,
    /// It did not get the lock.
    Failed,
}

/// `retire(k)` (section 4).
pub fn retire(rows: &ClientRows, f: Files, k: u8, op: Op) -> bool {
    let (cell, model) = match op {
        Op::Done => (Cell::RetireRename, "Rename"),
        Op::NoChange => (Cell::RetireNoChange, "NoChange"),
        Op::Failed => (Cell::RetireFailed, "Failed"),
    };
    let at = f.bits() | u128::from(k) << 8 | (op as u128) << 10;
    differs(cell, at, || {
        let krate = (rows.retire)(&key_ref(k, f.kintake), &f.view(rows));
        (
            format!("retire({}), {}", gname(k), f.words()),
            Ok(format!("{krate:?}")),
            model.to_string(),
        )
    })
}

/// `drop(k)` (section 4).
pub fn drop(rows: &ClientRows, f: Files, k: u8, op: Op) -> bool {
    let (cell, model) = match op {
        Op::Done => (Cell::DropRemove, "RemoveFolderThenFile"),
        Op::NoChange => (Cell::DropNoChange, "NoChange"),
        Op::Failed => (Cell::DropFailed, "Failed"),
    };
    let at = f.bits() | u128::from(k) << 8 | (op as u128) << 10;
    differs(cell, at, || {
        let krate = (rows.drop)(&key_ref(k, f.kintake), &f.view(rows));
        (
            format!("drop({}), {}", gname(k), f.words()),
            Ok(format!("{krate:?}")),
            model.to_string(),
        )
    })
}

/// A read of C4, the first of the run or a later one. The model counts no rounds: the first read
/// is round 1, a later one is compared as round 2 and as the last round that acts. The model's
/// result follows from its view: `retire`, C5, or the zero end.
pub fn c4(rows: &ClientRows, f: Files, first: bool, goes: C4Goes) -> bool {
    let (cell, n, model) = match goes {
        C4Goes::Retire(g) => (
            Cell::C4Retire,
            1 + u128::from(g),
            word("Retire", Some(g), ""),
        ),
        C4Goes::C5(g) => (Cell::C4C5, 5 + u128::from(g), word("C5", Some(g), "")),
        C4Goes::EndZero => (Cell::C4EndZero, 0, "EndZero".to_string()),
    };
    let rounds: &[u32] = if first { &[1] } else { &[2, MAX_ROUNDS] };
    rounds.iter().fold(false, |acc, &round| {
        let at = f.bits() | u128::from(round) << 8 | n << 16;
        acc | differs(cell, at, || {
            let krate = match (rows.c4)(&f.view(rows), round) {
                C4::EndZero => Ok("EndZero".to_string()),
                C4::Retire(k) => with_key("Retire", &k, f.kintake),
                C4::C5(k) => with_key("C5", &k, f.kintake),
                C4::Nonzero(why) => Err(format!("Nonzero({why:?})")),
            };
            (
                format!("round {round}, {}", f.words()),
                krate,
                model.clone(),
            )
        })
    })
}

/// Where the model's C4 goes from a read.
#[derive(Clone, Copy)]
pub enum C4Goes {
    Retire(u8),
    C5(u8),
    EndZero,
}

/// What the model's C4 does after a step of its round.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum After {
    ReadAgain,
    Drop,
    /// The run ended, not at a read that found no key.
    Nonzero,
}

/// C4 after a step of its round for generation k.
fn c4_after(rows: &ClientRows, step: C4Step, (k, kintake): (u8, u8), next: After) -> bool {
    let cell = match next {
        After::ReadAgain => Cell::AfterReadAgain,
        After::Drop => Cell::AfterDrop,
        After::Nonzero => Cell::AfterNonzero,
    };
    let n = match step {
        C4Step::Retire(op) => op as u128,
        C4Step::Drop(op) => 3 + op as u128,
        C4Step::Forget { confirmed } => 6 + u128::from(confirmed),
    };
    let at = n | u128::from(k) << 3 | u128::from(kintake) << 5 | (next as u128) << 8;
    differs(cell, at, || {
        let krate = match (rows.c4_after)(step, &key_ref(k, kintake)) {
            C4After::ReadAgain => Ok("ReadAgain".to_string()),
            C4After::Drop(j) => with_key("Drop", &j, kintake),
            C4After::Nonzero => Ok("Nonzero".to_string()),
        };
        let model = match next {
            After::Drop => word("Drop", Some(k), ""),
            other => format!("{other:?}"),
        };
        (format!("{step:?} for {}", gname(k)), krate, model)
    })
}

/// C4 after its `retire(k)`.
pub fn c4_after_retire(rows: &ClientRows, (k, kintake): (u8, u8), op: Op, next: After) -> bool {
    let op = match op {
        Op::Done => RetireOp::Rename,
        Op::NoChange => RetireOp::NoChange,
        Op::Failed => RetireOp::Failed,
    };
    c4_after(rows, C4Step::Retire(op), (k, kintake), next)
}

/// C4 after its `drop(k)`.
pub fn c4_after_drop(rows: &ClientRows, (k, kintake): (u8, u8), op: Op, next: After) -> bool {
    let op = match op {
        Op::Done => DropOp::RemoveFolderThenFile,
        Op::NoChange => DropOp::NoChange,
        Op::Failed => DropOp::Failed,
    };
    c4_after(rows, C4Step::Drop(op), (k, kintake), next)
}

/// Where C4 goes from the model's view.
pub fn c4_goes(view: u8) -> C4Goes {
    match (kv_active(view), kv_gen(view)) {
        (Some(g), _) => C4Goes::Retire(g),
        (_, Some(g)) => C4Goes::C5(g),
        _ => C4Goes::EndZero,
    }
}

// ------------------------------------------------------------------ planted rule changes

/// Planted rule changes of the client's rows, each a wrapper that spoils the crate's result in
/// one way; the comparison with the model's rules must find every one, on the row it spoils.
mod spoiled {
    use super::*;

    /// The read prefers `arena.key` when both files are there.
    pub fn key_view_active_first(lock: bool, retiring: &FileRead, active: &FileRead) -> KeyView {
        match rows::key_view(lock, &FileRead::Absent, active) {
            KeyView::Active(k) => KeyView::Active(k),
            _ => rows::key_view(lock, retiring, active),
        }
    }

    /// A retiring key is usable.
    pub fn usable_retiring<'v>(view: &'v KeyView, run_intake: &str) -> Option<&'v KeyRef> {
        match view {
            KeyView::Retiring(k) if rows::same_intake(&k.intake, run_intake) => Some(k),
            _ => rows::usable(view, run_intake),
        }
    }

    /// `make` creates a key beside a retiring one.
    pub fn make_beside_retiring(view: &KeyView) -> Make {
        match view {
            KeyView::Retiring(_) => Make::Create,
            _ => rows::make(view),
        }
    }

    /// C1 remembers a key that is not usable.
    pub fn c1_remembers_not_usable(answered: Option<&KeyRef>, _run_intake: &str) -> C1 {
        answered.map_or(C1::Nothing, |k| C1::Remember(k.clone()))
    }

    /// C1e marks with whatever key is active.
    pub fn c1e_marks_any_active(_remembered: Option<&KeyRef>, view: &KeyView) -> C1e {
        match view {
            KeyView::Active(k) => C1e::Mark(k.clone()),
            _ => C1e::NoMark,
        }
    }

    /// C2 makes snapshots under an active key that is not usable.
    pub fn c2_ignores_usable(view: &KeyView, run_intake: &str) -> C2 {
        match view {
            KeyView::Active(k) => C2::Snapshots(k.clone()),
            _ => rows::c2(view, run_intake),
        }
    }

    /// C2 writes the queued file though its `.ok` is there.
    pub fn c2_write_ignores_ok(
        view: &KeyView,
        run_intake: &str,
        snapshot: bool,
        file: FileNow,
    ) -> C2Write {
        let ok = Slot::Absent;
        rows::c2_write(view, run_intake, snapshot, FileNow { ok, ..file })
    }

    /// C0 on a key read that failed removes the folders, as with no key (E1).
    pub fn c0_failed_read_as_none(
        allowed: bool,
        try_lock: bool,
        view: &KeyView,
        run_intake: &str,
        listing: &[Folder],
        now: u64,
    ) -> SenderPlan {
        let view = match view {
            KeyView::Failed | KeyView::NoKey(_) => &KeyView::None,
            v => v,
        };
        rows::c0(allowed, try_lock, view, run_intake, listing, now)
    }

    /// C2 on a key read that failed does nothing and says nothing (E1).
    pub fn c2_failed_read_is_nothing(view: &KeyView, run_intake: &str) -> C2 {
        match rows::c2(view, run_intake) {
            C2::Failed => C2::Nothing,
            c => c,
        }
    }

    /// C2 takes an `.ok` that cannot be read for absent (R44).
    pub fn c2_write_unread_ok_is_absent(
        view: &KeyView,
        run_intake: &str,
        snapshot: bool,
        file: FileNow,
    ) -> C2Write {
        let ok = match file.ok {
            Slot::Unreadable => Slot::Absent,
            ok => ok,
        };
        rows::c2_write(view, run_intake, snapshot, FileNow { ok, ..file })
    }

    /// C2 leaves both files of the pair (E10).
    pub fn c2_write_keeps_pair(
        view: &KeyView,
        run_intake: &str,
        snapshot: bool,
        file: FileNow,
    ) -> C2Write {
        match rows::c2_write(view, run_intake, snapshot, file) {
            C2Write::RemoveQueued => C2Write::Skip,
            w => w,
        }
    }

    /// `prune` removes an `.ok` whose queued copy is listed (R44).
    pub fn prune_beside_listed(new: &CaseMessage, folder: &[PruneEntry]) -> BTreeSet<String> {
        let oks: Vec<PruneEntry> = folder
            .iter()
            .filter(|f| f.file.ends_with(rows::OK_SUFFIX))
            .cloned()
            .collect();
        rows::prune(new, &oks)
    }

    /// `prune` removes an `.ok` it cannot read (R44).
    pub fn prune_unread(new: &CaseMessage, folder: &[PruneEntry]) -> BTreeSet<String> {
        let mut out = rows::prune(new, folder);
        out.extend(
            folder
                .iter()
                .filter(|f| f.message.is_none() && f.file.ends_with(rows::OK_SUFFIX))
                .map(|f| f.file.clone()),
        );
        out
    }

    /// The listing with each file passed through `keep`.
    fn filtered(
        listing: &[Folder],
        keep: impl Fn(&Folder, &(String, Listed)) -> bool,
    ) -> Vec<Folder> {
        listing
            .iter()
            .map(|f| Folder {
                name: f.name.clone(),
                files: f.files.iter().filter(|x| keep(f, x)).cloned().collect(),
            })
            .collect()
    }

    /// C0 does not see an `.ok` that cannot be read: the queued copy is sent (R44).
    pub fn c0_unread_ok_unseen(
        allowed: bool,
        try_lock: bool,
        view: &KeyView,
        run_intake: &str,
        listing: &[Folder],
        now: u64,
    ) -> SenderPlan {
        let listing = filtered(listing, |_, (n, l)| {
            !(n.ends_with(rows::OK_SUFFIX) && *l == Listed::Unreadable)
        });
        rows::c0(allowed, try_lock, view, run_intake, &listing, now)
    }

    /// C0 sends the queued copy of a pair (E10).
    pub fn c0_sends_pair(
        allowed: bool,
        try_lock: bool,
        view: &KeyView,
        run_intake: &str,
        listing: &[Folder],
        now: u64,
    ) -> SenderPlan {
        let listing = filtered(listing, |f, (n, _)| {
            n.strip_suffix(rows::OK_SUFFIX)
                .is_none_or(|stem| !f.files.iter().any(|(x, _)| x == stem))
        });
        rows::c0(allowed, try_lock, view, run_intake, &listing, now)
    }

    /// C0 removes a file it cannot read, as one that holds no message (R44).
    pub fn c0_removes_unread(
        allowed: bool,
        try_lock: bool,
        view: &KeyView,
        run_intake: &str,
        listing: &[Folder],
        now: u64,
    ) -> SenderPlan {
        let listing: Vec<Folder> = listing
            .iter()
            .map(|f| Folder {
                name: f.name.clone(),
                files: (f.files.iter())
                    .map(|(n, l)| match l {
                        Listed::Unreadable => (n.clone(), Listed::NoMessage),
                        l => (n.clone(), l.clone()),
                    })
                    .collect(),
            })
            .collect();
        rows::c0(allowed, try_lock, view, run_intake, &listing, now)
    }

    /// A confirmed answer renames the file beside an `.ok` that cannot be read (R44).
    pub fn answer_renames_beside_unread_ok(
        sent: &Sent,
        class: &AnswerClass,
        now: u64,
        file: FileNow,
    ) -> Reaction {
        let ok = match file.ok {
            Slot::Unreadable => Slot::Absent,
            ok => ok,
        };
        rows::on_answer(sent, class, now, FileNow { ok, ..file })
    }

    /// An answer leaves both files of the pair (E10).
    pub fn answer_keeps_pair(
        sent: &Sent,
        class: &AnswerClass,
        now: u64,
        file: FileNow,
    ) -> Reaction {
        let mut r = rows::on_answer(sent, class, now, file);
        if r.file == Some(FileStep::RemoveQueued) {
            r.file = Some(FileStep::Keep);
        }
        r
    }

    /// C0 sends with an active key that is not usable.
    pub fn c0_ignores_usable(
        allowed: bool,
        try_lock: bool,
        view: &KeyView,
        run_intake: &str,
        listing: &[Folder],
        now: u64,
    ) -> SenderPlan {
        let intake = match view {
            KeyView::Active(k) => k.intake.as_str(),
            _ => run_intake,
        };
        rows::c0(allowed, try_lock, view, intake, listing, now)
    }

    /// C0 in state retiring removes the folders, as with no key.
    pub fn c0_retiring_removes(
        allowed: bool,
        try_lock: bool,
        view: &KeyView,
        run_intake: &str,
        listing: &[Folder],
        now: u64,
    ) -> SenderPlan {
        let mut plan = rows::c0(allowed, try_lock, view, run_intake, listing, now);
        if matches!(view, KeyView::Retiring(_)) {
            plan.remove_folders = listing.iter().map(|f| f.name.clone()).collect();
        }
        plan
    }

    /// C0 in state retiring sends what is queued under that key before C5.
    pub fn c0_retiring_sends(
        allowed: bool,
        try_lock: bool,
        view: &KeyView,
        run_intake: &str,
        listing: &[Folder],
        now: u64,
    ) -> SenderPlan {
        let mut plan = rows::c0(allowed, try_lock, view, run_intake, listing, now);
        if let KeyView::Retiring(k) = view {
            let active = KeyView::Active(k.clone());
            plan.send = rows::c0(allowed, try_lock, &active, &k.intake, listing, now).send;
        }
        plan
    }

    /// C0 in state retiring tries C5 only when a message is queued (draft 4's rule).
    pub fn c0_c5_needs_due(
        allowed: bool,
        try_lock: bool,
        view: &KeyView,
        run_intake: &str,
        listing: &[Folder],
        now: u64,
    ) -> SenderPlan {
        let mut plan = rows::c0(allowed, try_lock, view, run_intake, listing, now);
        if !listing
            .iter()
            .flat_map(|f| &f.files)
            .any(|(_, l)| matches!(l, Listed::Message { ok: false, .. }))
        {
            plan.c5 = None;
        }
        plan
    }

    /// A confirmed message stays queued.
    pub fn answer_keeps_confirmed(
        sent: &Sent,
        class: &AnswerClass,
        now: u64,
        file: FileNow,
    ) -> Reaction {
        let mut r = rows::on_answer(sent, class, now, file);
        if r.file == Some(FileStep::RenameOk) {
            r.file = Some(FileStep::Keep);
        }
        r
    }

    /// A `410` does nothing to the keys.
    pub fn answer_ignores_410(
        sent: &Sent,
        class: &AnswerClass,
        now: u64,
        file: FileNow,
    ) -> Reaction {
        let mut r = rows::on_answer(sent, class, now, file);
        if *class == AnswerClass::Gone {
            r.key = None;
        }
        r
    }

    /// A `forget` without a confirmed answer drops the key all the same.
    pub fn answer_drops_unconfirmed(
        sent: &Sent,
        class: &AnswerClass,
        now: u64,
        file: FileNow,
    ) -> Reaction {
        match sent {
            Sent::Forget(k, _) => Reaction {
                file: None,
                key: Some(KeyStep::Drop(k.clone())),
                exit: None,
            },
            Sent::Case(_) => rows::on_answer(sent, class, now, file),
        }
    }

    /// `retire(k)` renames whatever `arena.key` holds, not the key it was asked for.
    pub fn retire_another_key(k: &KeyRef, view: &KeyView) -> RetireOp {
        match view {
            KeyView::Active(_) => RetireOp::Rename,
            _ => rows::retire(k, view),
        }
    }

    /// `drop(k)` acts on the active file.
    pub fn drop_acts_on_active(k: &KeyRef, view: &KeyView) -> DropOp {
        match view {
            KeyView::Active(_) => DropOp::RemoveFolderThenFile,
            _ => rows::drop(k, view),
        }
    }

    /// C7 retires whatever key is active (an earlier text's rule).
    pub fn c7_any_active(view: &KeyView, j: &KeyRef) -> C7 {
        match view {
            KeyView::Active(k) => C7::RetireThenC5(k.clone()),
            _ => rows::c7(view, j),
        }
    }

    /// C4 ends zero after its first drop: a later read that finds an active key acts no more.
    pub fn c4_ends_after_drop(view: &KeyView, round: u32) -> C4 {
        match view {
            KeyView::Active(_) if round > 1 => C4::EndZero,
            _ => rows::c4(view, round),
        }
    }

    /// C4 takes a step another process did for a failure.
    pub fn c4_after_no_change_fails(step: C4Step, k: &KeyRef) -> C4After {
        match step {
            C4Step::Retire(RetireOp::NoChange) | C4Step::Drop(DropOp::NoChange) => C4After::Nonzero,
            _ => rows::c4_after(step, k),
        }
    }
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::super::{planted, Bugs};
    use super::*;

    /// `CELLS` stands in the order of `Cell`, and no cell is without a search: a row that no
    /// search compares fails here, and one that a search stops comparing fails in that search
    /// (`Summary::assert_covers`).
    #[test]
    fn every_client_cell_is_compared_somewhere() {
        for (i, (cell, name, searches)) in CELLS.iter().enumerate() {
            assert_eq!(
                *cell as usize, i,
                "{name} stands at another place than {cell:?}"
            );
            assert!(!searches.is_empty(), "no search compares {name}");
            assert!(searches.iter().all(|n| (1..=11).contains(n)), "{name}");
        }
    }

    /// The adapter alone, over every pair of key files and both intakes: the generations are
    /// different voters, their key files read back as them, and the two reads agree.
    #[test]
    fn client_adapter_round_trip() {
        memo_reset();
        for kintake in 0..1u8 << MAX_GENS {
            for g in 0..MAX_GENS as u8 {
                assert_eq!(gen_of(&key_ref(g, kintake), kintake), Ok(g));
            }
            for act in 0..=MAX_GENS as u8 {
                for ret in 0..=MAX_GENS as u8 {
                    let h = Home {
                        act,
                        ret,
                        ..Home::default()
                    };
                    let (f, view) = (Files::read(&h, kintake), key_view(&h));
                    assert!(!read(&CLIENT_ROWS, f, view), "{}", f.words());
                    assert_eq!(
                        f.locked(true).view(&CLIENT_ROWS),
                        KeyView::Failed,
                        "{}",
                        f.words()
                    );
                    // The view a run keeps reads back as the same view.
                    let kept = Files::of_view(view, kintake);
                    assert_eq!(kept.view(&CLIENT_ROWS), f.view(&CLIENT_ROWS));
                }
            }
        }
        assert_eq!(memo_summary().first, None);
    }

    /// The crate's client rows spoiled in one way: the explorer must find CLIENT, and the first
    /// difference must lie on `row`.
    fn planted_client(title: &str, rows: ClientRows, row: &str, cfg: Cfg) {
        let cfg = Cfg {
            client_rows: rows,
            ..cfg
        };
        let run = planted(&format!("planted: {title}"), cfg);
        assert!(
            run.found[CLIENT].is_some(),
            "the explorer must find the spoiled client row: {title}"
        );
        let first = run.client.first.expect("a found CLIENT has a difference");
        assert!(
            first.starts_with(row),
            "the first difference must lie on {row}: {first}"
        );
    }

    /// One intake, no damage.
    fn small() -> Cfg {
        Cfg::small(CLIENT, Bugs::default())
    }

    /// A run is configured for one of two intakes.
    fn two_intakes() -> Cfg {
        Cfg {
            intakes: 2,
            reads: 1,
            ..small()
        }
    }

    #[test]
    fn planted_client_key_view_active_first_is_found() {
        planted_client(
            "the key state is read from arena.key first",
            ClientRows {
                key_view: spoiled::key_view_active_first,
                ..CLIENT_ROWS
            },
            // Both files are there only after a put-back; before it, the spoil reads an active key
            // where `arena.key.retiring` cannot be read - a failed read taken for none (E1).
            "a failed key read",
            Cfg {
                reads: 0,
                damage: 2,
                dmg_key: true,
                ..small()
            },
        );
    }

    #[test]
    fn planted_client_usable_retiring_is_found() {
        planted_client(
            "a retiring key is usable",
            ClientRows {
                usable: spoiled::usable_retiring,
                ..CLIENT_ROWS
            },
            "usable",
            small(),
        );
    }

    #[test]
    fn planted_client_make_beside_retiring_is_found() {
        planted_client(
            "`make` creates a key beside a retiring one",
            ClientRows {
                make: spoiled::make_beside_retiring,
                ..CLIENT_ROWS
            },
            "make",
            small(),
        );
    }

    #[test]
    fn planted_client_c1_remembers_not_usable_is_found() {
        planted_client(
            "C1 remembers a key that is not usable",
            ClientRows {
                c1: spoiled::c1_remembers_not_usable,
                ..CLIENT_ROWS
            },
            "C1:",
            two_intakes(),
        );
    }

    #[test]
    fn planted_client_c1e_marks_any_active_is_found() {
        planted_client(
            "C1e marks with any active key",
            ClientRows {
                c1e: spoiled::c1e_marks_any_active,
                ..CLIENT_ROWS
            },
            "C1e",
            small(),
        );
    }

    #[test]
    fn planted_client_c2_ignores_usable_is_found() {
        planted_client(
            "C2 makes snapshots under a key that is not usable",
            ClientRows {
                c2: spoiled::c2_ignores_usable,
                ..CLIENT_ROWS
            },
            "C2:",
            two_intakes(),
        );
    }

    #[test]
    fn planted_client_c2_write_ignores_ok_is_found() {
        planted_client(
            "C2 writes a file whose .ok is there",
            ClientRows {
                c2_write: spoiled::c2_write_ignores_ok,
                ..CLIENT_ROWS
            },
            "C2's write",
            small(),
        );
    }

    #[test]
    fn planted_client_c0_failed_read_as_none_is_found() {
        planted_client(
            "C0 on a failed key read removes the folders",
            ClientRows {
                c0: spoiled::c0_failed_read_as_none,
                ..CLIENT_ROWS
            },
            "a failed key read",
            small(),
        );
    }

    #[test]
    fn planted_client_c2_failed_read_is_nothing_is_found() {
        planted_client(
            "C2 on a failed key read does nothing",
            ClientRows {
                c2: spoiled::c2_failed_read_is_nothing,
                ..CLIENT_ROWS
            },
            "a failed key read",
            small(),
        );
    }

    #[test]
    fn planted_client_c2_write_unread_ok_is_absent_is_found() {
        planted_client(
            "C2 takes an .ok that cannot be read for absent",
            ClientRows {
                c2_write: spoiled::c2_write_unread_ok_is_absent,
                ..CLIENT_ROWS
            },
            "C2's write: R44",
            small(),
        );
    }

    #[test]
    fn planted_client_c2_write_keeps_pair_is_found() {
        planted_client(
            "C2 leaves both files of the pair",
            ClientRows {
                c2_write: spoiled::c2_write_keeps_pair,
                ..CLIENT_ROWS
            },
            "C2's write: R44",
            small(),
        );
    }

    #[test]
    fn planted_client_prune_beside_listed_is_found() {
        planted_client(
            "prune removes an .ok whose queued copy is listed",
            ClientRows {
                prune: spoiled::prune_beside_listed,
                ..CLIENT_ROWS
            },
            "C2's prune",
            small(),
        );
    }

    #[test]
    fn planted_client_prune_unread_is_found() {
        planted_client(
            "prune removes an .ok it cannot read",
            ClientRows {
                prune: spoiled::prune_unread,
                ..CLIENT_ROWS
            },
            "C2's prune",
            small(),
        );
    }

    #[test]
    fn planted_client_c0_unread_ok_unseen_is_found() {
        planted_client(
            "C0 sends beside an .ok that cannot be read",
            ClientRows {
                c0: spoiled::c0_unread_ok_unseen,
                ..CLIENT_ROWS
            },
            "C0: R44",
            small(),
        );
    }

    #[test]
    fn planted_client_c0_sends_pair_is_found() {
        planted_client(
            "C0 sends the queued copy of a pair",
            ClientRows {
                c0: spoiled::c0_sends_pair,
                ..CLIENT_ROWS
            },
            "C0: R44",
            small(),
        );
    }

    #[test]
    fn planted_client_c0_removes_unread_is_found() {
        planted_client(
            "C0 removes a file it cannot read",
            ClientRows {
                c0: spoiled::c0_removes_unread,
                ..CLIENT_ROWS
            },
            "C0: R44",
            small(),
        );
    }

    #[test]
    fn planted_client_answer_renames_beside_unread_ok_is_found() {
        planted_client(
            "a confirmed answer renames beside an .ok that cannot be read",
            ClientRows {
                on_answer: spoiled::answer_renames_beside_unread_ok,
                ..CLIENT_ROWS
            },
            "answer to a case message: R44",
            small(),
        );
    }

    #[test]
    fn planted_client_answer_keeps_pair_is_found() {
        planted_client(
            "an answer leaves both files of the pair",
            ClientRows {
                on_answer: spoiled::answer_keeps_pair,
                ..CLIENT_ROWS
            },
            "answer to a case message: R44",
            small(),
        );
    }

    #[test]
    fn planted_client_c0_ignores_usable_is_found() {
        planted_client(
            "C0 sends with a key that is not usable",
            ClientRows {
                c0: spoiled::c0_ignores_usable,
                ..CLIENT_ROWS
            },
            "C0: active, not usable",
            two_intakes(),
        );
    }

    #[test]
    fn planted_client_c0_retiring_removes_is_found() {
        planted_client(
            "C0 removes folders while a key is retiring",
            ClientRows {
                c0: spoiled::c0_retiring_removes,
                ..CLIENT_ROWS
            },
            "C0: retiring",
            small(),
        );
    }

    #[test]
    fn planted_client_c0_retiring_sends_is_found() {
        planted_client(
            "C0 sends case messages while a key is retiring",
            ClientRows {
                c0: spoiled::c0_retiring_sends,
                ..CLIENT_ROWS
            },
            "C0: retiring",
            small(),
        );
    }

    #[test]
    fn planted_client_c0_c5_needs_due_is_found() {
        planted_client(
            "C0 tries C5 only when a message is queued",
            ClientRows {
                c0: spoiled::c0_c5_needs_due,
                ..CLIENT_ROWS
            },
            "C0: retiring",
            small(),
        );
    }

    #[test]
    fn planted_client_answer_keeps_confirmed_is_found() {
        planted_client(
            "a confirmed message stays queued",
            ClientRows {
                on_answer: spoiled::answer_keeps_confirmed,
                ..CLIENT_ROWS
            },
            "answer to a case message: confirmed",
            small(),
        );
    }

    #[test]
    fn planted_client_answer_ignores_410_is_found() {
        planted_client(
            "a 410 does nothing",
            ClientRows {
                on_answer: spoiled::answer_ignores_410,
                ..CLIENT_ROWS
            },
            "answer to a case message: 410",
            small(),
        );
    }

    #[test]
    fn planted_client_answer_drops_unconfirmed_is_found() {
        planted_client(
            "a `forget` that is not confirmed drops the key",
            ClientRows {
                on_answer: spoiled::answer_drops_unconfirmed,
                ..CLIENT_ROWS
            },
            "answer to a forget: anything else",
            small(),
        );
    }

    #[test]
    fn planted_client_retire_another_key_is_found() {
        planted_client(
            "`retire` renames another key than the one read",
            ClientRows {
                retire: spoiled::retire_another_key,
                ..CLIENT_ROWS
            },
            "retire",
            Cfg {
                reads: 0,
                ..small()
            },
        );
    }

    #[test]
    fn planted_client_drop_acts_on_active_is_found() {
        planted_client(
            "`drop` acts on the active file",
            ClientRows {
                drop: spoiled::drop_acts_on_active,
                ..CLIENT_ROWS
            },
            "drop",
            Cfg {
                reads: 0,
                ..small()
            },
        );
    }

    #[test]
    fn planted_client_c7_any_active_is_found() {
        planted_client(
            "C7 retires whatever key is active",
            ClientRows {
                c7: spoiled::c7_any_active,
                ..CLIENT_ROWS
            },
            "C7",
            Cfg {
                replies: 3,
                rules: 1,
                reads: 1,
                ..small()
            },
        );
    }

    #[test]
    fn planted_client_c4_ends_after_drop_is_found() {
        planted_client(
            "C4 ends zero after its first drop",
            ClientRows {
                c4: spoiled::c4_ends_after_drop,
                ..CLIENT_ROWS
            },
            "C4: Retire",
            Cfg {
                reads: 0,
                ..small()
            },
        );
    }

    #[test]
    fn planted_client_c4_after_no_change_fails_is_found() {
        planted_client(
            "C4 ends nonzero at a step another process did",
            ClientRows {
                c4_after: spoiled::c4_after_no_change_fails,
                ..CLIENT_ROWS
            },
            "C4 after a step",
            Cfg {
                reads: 0,
                ..small()
            },
        );
    }
}

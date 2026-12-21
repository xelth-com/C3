//! What a deletion of events and complaints may do, as one function of what was read (the [`View`]) and
//! what was asked (the [`Request`]) - `.collab/votes-b/deletion.md`, sections 1 to 3. No I/O: the edge in
//! [`super::complaint`] reads the view, asks the user and carries the [`Plan`] out.

use serde::{Deserialize, Serialize};

/// The phase of a deletion record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// The intake was, or is about to be, asked; nothing it said confirmed the deletion. A record written
    /// before the phases has none: this one.
    #[default]
    Pending,
    /// The intake confirmed it; the local files are owed.
    Confirmed,
    /// The local cleanup began. With a reference the intake confirmed it, without one it was not asked, or
    /// knows none of the references.
    Cleaning,
}

impl Phase {
    /// The word in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Pending => "pending",
            Phase::Confirmed => "confirmed",
            Phase::Cleaning => "cleaning",
        }
    }
}

/// A deletion record (`forget-pending.json`). While one is there - in any phase, unread included -
/// nothing is queued or sent.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Record {
    /// The instance it is about (`""`: none).
    pub instance_id: String,
    /// The reference the DELETE names; see [`Record::reference`].
    pub public_ref: String,
    /// When the deletion was first asked for.
    pub since: String,
    /// How many requests were made. Not compared.
    pub attempts: u32,
    /// Written empty: an older C3 takes a record without it for none. Not compared.
    pub last_error: String,
    #[serde(default)]
    pub phase: Phase,
    /// The local files are owed once the intake confirmed.
    #[serde(default)]
    pub duty: bool,
}

impl Record {
    /// The reference it holds; one that is no public_ref is none.
    pub fn reference(&self) -> Option<&str> {
        Some(self.public_ref.as_str()).filter(|r| is_public_ref(r))
    }

    /// Whether only the local cleanup is left.
    pub fn cleanup_due(&self) -> bool {
        self.phase != Phase::Pending
    }

    fn same(&self, other: &Record) -> bool {
        self.phase == other.phase
            && self.instance_id == other.instance_id
            && self.reference() == other.reference()
            && self.since == other.since
            && self.duty == other.duty
    }
}

/// `^[A-Za-z0-9._-]{1,128}$`.
pub(crate) fn is_public_ref(r: &str) -> bool {
    !r.is_empty()
        && r.len() <= 128
        && r.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Why a deletion record that is there is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// It cannot be read now.
    Unreadable(String),
    /// It was read, and its bytes are no record.
    NoRecord(String),
}

/// The deletion record as one read found it. Unread is never absent.
#[derive(Debug, Clone)]
pub enum RecordSlot {
    Absent,
    Unread(Fault),
    Is(Record),
}

/// The salt as one read found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Salt {
    Absent,
    /// It is there and cannot be read now: it may name any instance.
    Unread(String),
    /// It names no instance (empty, or not UTF-8): a producer replaces it.
    Blank,
    /// The instance it names.
    Names(String),
}

/// The stored references as one read found them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refs {
    /// No file, or no line that is not blank.
    Absent,
    Unread(String),
    /// There are lines, and none gives a public_ref.
    Damaged,
    /// The one of the last line that gives one.
    Newest(String),
}

/// What a deletion is decided on.
#[derive(Debug, Clone)]
pub struct View {
    pub record: RecordSlot,
    pub salt: Salt,
    pub refs: Refs,
}

/// The first value in which a second look differs from the first: what it was, what it is.
#[derive(Debug, Clone)]
pub enum Change {
    Record(RecordSlot, RecordSlot),
    Salt(Salt, Salt),
    Refs(Refs, Refs),
}

impl View {
    /// What differs in `now`. Two reads that failed are the same value, whatever they failed with.
    pub fn changed(&self, now: &View) -> Option<Change> {
        let record = match (&self.record, &now.record) {
            (RecordSlot::Absent, RecordSlot::Absent)
            | (RecordSlot::Unread(_), RecordSlot::Unread(_)) => true,
            (RecordSlot::Is(a), RecordSlot::Is(b)) => a.same(b),
            _ => false,
        };
        let salt = matches!((&self.salt, &now.salt), (Salt::Unread(_), Salt::Unread(_)))
            || self.salt == now.salt;
        let refs = matches!((&self.refs, &now.refs), (Refs::Unread(_), Refs::Unread(_)))
            || self.refs == now.refs;
        if !record {
            Some(Change::Record(self.record.clone(), now.record.clone()))
        } else if !salt {
            Some(Change::Salt(self.salt.clone(), now.salt.clone()))
        } else if !refs {
            Some(Change::Refs(self.refs.clone(), now.refs.clone()))
        } else {
            None
        }
    }

    fn record(&self) -> Option<&Record> {
        match &self.record {
            RecordSlot::Is(r) => Some(r),
            _ => None,
        }
    }
}

/// The command a deletion was asked with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// `c3 forget-me`: also the stored reference counts, and the local files go with the rest.
    ForgetMe,
    /// `c3 telemetry --forget`.
    Forget,
}

/// What is asked. A typed reference is a public_ref: another one is a usage error, before any read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub command: Command,
    pub typed: Option<String>,
    /// `--local`.
    pub local: bool,
}

/// Why nothing may be asked or removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The deletion record is not known.
    Record(Fault),
    /// The salt cannot be read.
    Salt(String),
    /// The record names one instance (`""`: none), the salt another.
    TwoInstances { record: String, salt: String },
    /// Which references there are cannot be told: why they cannot be read, or `None` - no line of them
    /// holds one.
    References(Option<String>),
    /// A reference was typed and there is no instance to name with it.
    NoInstance,
    /// The intake's address C3 is set to is refused. Not a row of the table: the edge adds it.
    Address(String),
}

/// What a deletion does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    Refused(Refusal),
    /// The recorded cleanup of `instance` alone; `confirmed`: the record says the intake confirmed it.
    Finish {
        instance: String,
        confirmed: bool,
    },
    /// The DELETE of `instance` with each of `references` until one is confirmed; `duty`: then the
    /// local files go; `way_out`: they go also when the intake knows none of them.
    Remote {
        instance: String,
        references: Vec<String>,
        duty: bool,
        way_out: bool,
    },
    /// The local files of `instance` alone; `keep`: a pending deletion's record stays.
    LocalOnly {
        instance: String,
        keep: bool,
    },
    Nothing,
}

/// The table of section 3: the first row that fits.
pub fn plan(view: &View, request: &Request) -> Plan {
    if let RecordSlot::Unread(why) = &view.record {
        return Plan::Refused(Refusal::Record(why.clone()));
    }
    if let Salt::Unread(why) = &view.salt {
        return Plan::Refused(Refusal::Salt(why.clone()));
    }
    let record = view.record();
    let salt = match &view.salt {
        Salt::Names(id) => id.as_str(),
        _ => "",
    };
    let instance = record.map_or(salt, |r| r.instance_id.as_str()).to_string();
    if !salt.is_empty() && salt != instance {
        return Plan::Refused(Refusal::TwoInstances {
            record: instance,
            salt: salt.to_string(),
        });
    }
    let phase = record.map(|r| r.phase);
    let cleaning = phase == Some(Phase::Cleaning);
    if phase == Some(Phase::Confirmed) || (cleaning && record.and_then(Record::reference).is_some())
    {
        return Plan::Finish {
            instance,
            confirmed: true,
        };
    }
    let references = match references(view, request, !instance.is_empty()) {
        Ok(references) => references,
        Err(untold) => return Plan::Refused(untold),
    };
    if !references.is_empty() {
        if instance.is_empty() {
            return Plan::Refused(Refusal::NoInstance);
        }
        return Plan::Remote {
            instance,
            references,
            duty: cleaning
                || record.is_some_and(|r| r.duty)
                || request.local
                || request.command == Command::ForgetMe,
            way_out: request.local && request.typed.is_none(),
        };
    }
    if cleaning {
        Plan::Finish {
            instance,
            confirmed: false,
        }
    } else if request.local {
        Plan::LocalOnly {
            instance,
            keep: record.is_some(),
        }
    } else {
        Plan::Nothing
    }
}

/// The references in the order they are tried, each once (section 2): that of a pending record, the typed
/// one, the stored one - or why they cannot be told. `named`: there is an instance.
fn references(view: &View, request: &Request, named: bool) -> Result<Vec<String>, Refusal> {
    let pending = view.record().filter(|r| r.phase == Phase::Pending);
    let typed = request.typed.as_ref();
    let stored_count = request.command == Command::ForgetMe || pending.is_some();
    let stored = match &view.refs {
        Refs::Newest(r) if stored_count => Some(r.as_str()),
        Refs::Unread(why) if stored_count && typed.is_none() => {
            return Err(Refusal::References(Some(why.clone())))
        }
        _ => None,
    };
    let known = [
        pending.and_then(Record::reference),
        typed.map(String::as_str),
        stored,
    ];
    let mut out: Vec<String> = Vec::new();
    for r in known.into_iter().flatten() {
        // without an instance only a typed one counts
        if (named || typed.is_some_and(|t| t == r)) && !out.iter().any(|o| o == r) {
            out.push(r.to_string());
        }
    }
    if out.is_empty() && stored_count && view.refs == Refs::Damaged && !request.local {
        return Err(Refusal::References(None));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// The view and the request of a row of the vectors.
    fn asked(row: &Value) -> (View, Request) {
        let text = |v: &Value| v.as_str().map(str::to_string);
        let record = match &row[0] {
            Value::Null => RecordSlot::Absent,
            Value::Array(r) => RecordSlot::Is(Record {
                phase: serde_json::from_value(r[0].clone()).unwrap(),
                instance_id: text(&r[1]).unwrap(),
                public_ref: text(&r[2]).unwrap_or_default(),
                duty: r[3].as_bool().unwrap(),
                ..Record::default()
            }),
            _ => RecordSlot::Unread(Fault::NoRecord("e".into())),
        };
        let salt = match row[1].as_str() {
            None => Salt::Absent,
            Some("unread") => Salt::Unread("e".into()),
            Some("blank") => Salt::Blank,
            Some(id) => Salt::Names(id.into()),
        };
        let refs = match row[2].as_str() {
            None => Refs::Absent,
            Some("unread") => Refs::Unread("e".into()),
            Some("damaged") => Refs::Damaged,
            Some(r) => Refs::Newest(r.into()),
        };
        let request = Request {
            command: match row[3].as_str() {
                Some("forget-me") => Command::ForgetMe,
                _ => Command::Forget,
            },
            typed: text(&row[4]),
            local: row[5].as_bool().unwrap(),
        };
        (View { record, salt, refs }, request)
    }

    /// A plan as the vectors write it: [plan, instance, references, duty, why].
    fn as_vector(plan: &Plan) -> Value {
        match plan {
            Plan::Refused(why) => {
                let why = match why {
                    Refusal::Record(_) => "R",
                    Refusal::Salt(_) => "S",
                    Refusal::TwoInstances { .. } => "two",
                    Refusal::References(_) => "P",
                    Refusal::NoInstance => "none",
                    Refusal::Address(_) => "address",
                };
                json!(["refused", null, null, null, why])
            }
            Plan::Finish { instance, .. } => json!(["finish", instance, null, null, null]),
            Plan::Remote {
                instance,
                references,
                duty,
                way_out,
            } => {
                let why = way_out.then_some("way-out");
                json!(["remote", instance, references, duty, why])
            }
            Plan::LocalOnly { instance, keep } => json!(["local", instance, null, keep, null]),
            Plan::Nothing => json!(["nothing", null, null, null, null]),
        }
    }

    // Sections 2 and 3: every row of the table the model made, not this code.
    #[test]
    fn the_table_is_the_models() {
        let vectors: Value =
            serde_json::from_str(include_str!("../../tests/deletion_table.json")).unwrap();
        let rows = vectors["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 4576);
        for row in rows {
            let (view, request) = asked(row);
            assert_eq!(as_vector(&plan(&view, &request)), row[6], "{row}");
        }
    }

    // Section 1: every value is compared but `attempts` and `last_error`, and two failed reads are one
    // value; section 4: one value that differs is a difference.
    #[test]
    fn a_view_is_compared_value_by_value() {
        let record = Record {
            instance_id: "X".into(),
            public_ref: "T-1".into(),
            since: "a".into(),
            ..Record::default()
        };
        let at = |record: &Record, salt: Salt, refs: Refs| View {
            record: RecordSlot::Is(record.clone()),
            salt,
            refs,
        };
        let named = || Salt::Names("X".into());
        let first = at(&record, named(), Refs::Absent);
        let same = Record {
            attempts: 7,
            last_error: "e".into(),
            ..record.clone()
        };
        assert!(first.changed(&at(&same, named(), Refs::Absent)).is_none());
        type Edit = fn(&mut Record);
        let edits: [Edit; 5] = [
            |r| r.phase = Phase::Cleaning,
            |r| r.instance_id = "Y".into(),
            |r| r.public_ref = "T-2".into(),
            |r| r.since = "b".into(),
            |r| r.duty = true,
        ];
        for edit in edits {
            let mut other = record.clone();
            edit(&mut other);
            let change = first.changed(&at(&other, named(), Refs::Absent));
            assert!(matches!(change, Some(Change::Record(..))), "{other:?}");
        }
        for salt in [
            Salt::Absent,
            Salt::Blank,
            Salt::Names("Y".into()),
            Salt::Unread("e".into()),
        ] {
            let change = first.changed(&at(&record, salt.clone(), Refs::Absent));
            assert!(matches!(change, Some(Change::Salt(..))), "{salt:?}");
        }
        for refs in [
            Refs::Damaged,
            Refs::Newest("T-1".into()),
            Refs::Unread("e".into()),
        ] {
            let change = first.changed(&at(&record, named(), refs.clone()));
            assert!(matches!(change, Some(Change::Refs(..))), "{refs:?}");
        }
        let unread = |e: &str| View {
            record: RecordSlot::Unread(Fault::Unreadable(e.into())),
            salt: Salt::Unread(e.into()),
            refs: Refs::Unread(e.into()),
        };
        assert!(unread("a").changed(&unread("b")).is_none());
        assert!(unread("a").changed(&first).is_some());
    }

    // A record's phase is one of three; without one it is a record from before the phases, and without
    // the duty the local files are not owed.
    #[test]
    fn a_record_is_read_as_the_page_says() {
        let read = |more: &str| {
            serde_json::from_str::<Record>(&format!(
                r#"{{"instance_id":"X","public_ref":"no/ref","since":"","attempts":1,"last_error":""{more}}}"#
            ))
        };
        let old = read("").unwrap();
        assert!(old.phase == Phase::Pending && !old.duty && old.reference().is_none());
        assert!(read(r#","phase":"cleaning","duty":true"#).unwrap().duty);
        assert!(read(r#","phase":"done""#).is_err());
    }
}

//! The corpus as text (feature `vectors`): the files of `vectors/`, so that a consumer's own
//! tests can run the same vectors - the hub runs `hub.json` through its storage. The shapes are
//! in [`README`]. Nothing in the crate's own code reads these.

/// `vectors/README.md`: the shape of every file.
pub const README: &str = include_str!("../vectors/README.md");
/// `vectors/base.json`: the worked examples the acceptor recomputed.
pub const BASE: &str = include_str!("../vectors/base.json");
/// `vectors/requests.json`: request bodies and what the wire checks answer.
pub const REQUESTS: &str = include_str!("../vectors/requests.json");
/// `vectors/answers.json`: answers as the client sees them, confirmed or not.
pub const ANSWERS: &str = include_str!("../vectors/answers.json");
/// `vectors/merge.json`: the merge of section 6, single steps and sequences.
pub const MERGE: &str = include_str!("../vectors/merge.json");
/// `vectors/hub.json`: sequences through the rows H1-H6 with the stored state after each step.
pub const HUB: &str = include_str!("../vectors/hub.json");
/// `vectors/ledger.json`: the client's fixtures (records to payload).
pub const LEDGER: &str = include_str!("../vectors/ledger.json");

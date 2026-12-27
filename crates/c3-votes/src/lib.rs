//! Arena votes, variant B - the pure layer the hub and C3 share.
//!
//! The contract is `.collab/arena/votes-b.md` (frozen 2026-12-19); this crate is its sections
//! 6 and 7 and the wire-relevant words of sections 1 and 8, so that two implementations have
//! nothing to differ in:
//! - [`payload`]: the six payloads - values, the exact byte templates, a strict decoder;
//! - [`request`]: the request body, the signed bytes, the message name, the voter id, and the
//!   hub's checks in their order (413, 400, 401, 400) with signature verification injected;
//! - [`answer`]: building the answers (hub) and reading them (client: "confirmed", the class of
//!   an answer, the delay of a `429`);
//! - [`merge`]: the merge of a case message into a stored case, the limit as a parameter;
//! - [`hub`]: the rows H1-H6 as pure functions;
//! - [`code`]: the code of a GitHub attempt;
//! - [`limits`]: the limits of `"v":2`.
//!
//! Nothing here is impure: no clock, files, locks, HTTP, environment, randomness or printing.
//! The clock value, the random bits of a code, the hub's caps, the accepted rules numbers and
//! the signature check are inputs. Where the text leaves a choice to this layer the code
//! follows the coordinator's rulings (R1-R9, cited at the place); `SENTENCES.md` maps the text's
//! sentences and the rulings to the tests.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// A fixed-size id written as lowercase hex on the wire.
macro_rules! hex_id {
    ($(#[$doc:meta])* $name:ident, $n:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub [u8; $n]);

        impl $name {
            /// Reads exactly the lowercase hex form; `None` for anything else.
            pub fn from_hex(text: &str) -> Option<Self> {
                $crate::hex::decode_lower::<$n>(text.as_bytes()).map($name)
            }

            /// The lowercase hex form.
            pub fn to_hex(&self) -> String {
                $crate::hex::encode(&self.0)
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}({})", stringify!($name), self.to_hex())
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.to_hex())
            }
        }
    };
}

pub mod answer;
pub mod code;
pub mod hex;
pub mod hub;
mod json;
pub mod limits;
pub mod merge;
pub mod payload;
pub mod request;
#[cfg(feature = "vectors")]
pub mod vectors;

pub use answer::{
    classify, confirmed, retry_after_delay, Answer, AnswerClass, Confirmed, ErrorWord, LinkState,
};
pub use code::Code;
pub use hub::{
    h6_confirm, hub_step, in_time, remove_run_out, time_left, until_of, Account, AccountHash,
    CodeCandidate, H6Answer, H6Step, HubContext, HubResult, Month, Step, StoredCase, Voter,
    VoterRead,
};
pub use json::JsonError;
pub use limits::Limits;
pub use merge::{merge, merge_message, CaseAnswer, CaseState, Merged};
pub use payload::{
    body_len, CaseContent, CaseId, CaseMessage, Model, Nonce, Outcome, Payload, PayloadError,
    Player, RequestKind, Token,
};
pub use request::{
    check_payload, check_request, encode_body, message_name, signed_bytes, voter_id, Checked, Name,
    Refusal, RefusalReason, Verified, VoterId,
};

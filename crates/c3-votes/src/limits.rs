//! The limits of `"v":2` and the other fixed numbers of sections 6 and 7.
//!
//! The logic never names a number: every function that depends on a limit takes a [`Limits`],
//! so a bounded explorer can run the same code with tiny limits. [`Limits::V2`] (also the
//! [`Default`]) holds the production values; a hub and a client of `"v":2` pass it.
//!
//! Caps of the hub (cases per voter, new voters) and the rate limit are NOT here: the text gives
//! them no value - they are the hub's policy and enter the rows as inputs
//! ([`crate::hub::HubContext`]).

/// Section 7, form 1: "`<T>`: 1 to 1024 tokens"; form 2: "more than 1024 tokens"; section 6,
/// merge step 1: "`U ∪ S` has more than 1024 tokens: the case is `over`".
pub const MAX_TOKENS: usize = 1024;

/// Section 7, form 1: "and then `<U>` is 1 to 200"; form 2: "more than 200 units".
pub const MAX_UNITS: u32 = 200;

/// Section 7, form 1: "it is 2 to 32 players"; form 2: "more than 32 players".
pub const MAX_PLAYERS: usize = 32;

/// Section 7: "The body is at most 32768 bytes (`413`)"; form 2: "or when the body written as
/// above would be longer than 32768 bytes".
pub const MAX_BODY: usize = 32768;

/// Section 7, the code: "It is in time for 600 seconds."; the answer to `link`:
/// "`expires_in` (an integer from 1 to 600: seconds left)". Ruling R3 (revised): a code issued
/// at second `t` is in time from `t` to `until = t + 599`, with `until - now + 1` seconds left
/// (600 at the issue, 1 at `until`); at `until + 1` it has run out.
pub const CODE_LIFETIME: u64 = 600;

/// Section 7: "C3 takes a delay from it when it is an integer from 0 to 86400".
pub const RETRY_AFTER_MAX: u64 = 86_400;

/// Section 7: "in every other case (no such header, a date, anything else) the delay is 3600
/// seconds".
pub const RETRY_AFTER_FALLBACK: u64 = 3_600;

/// Section 7, form 1: "then `<U>` is 1 to 200" - and "2 to 32 players": the least number of
/// players of a form-1 outcome that has players. Fixed by the grammar, not a limit.
pub const MIN_PLAYERS: usize = 2;

/// The limits one run of the code works under. Production: [`Limits::V2`].
///
/// Section 7: "These four limits belong to `"v":2`: a build with other limits speaks another
/// version." Other values are for bounded exploration and tests only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Limits {
    /// Most tokens of one form-1 message, and of the merged `U` of a case (merge step 1).
    pub max_tokens: usize,
    /// Most units of a form-1 outcome.
    pub max_units: u32,
    /// Most players of a form-1 outcome.
    pub max_players: usize,
    /// Most bytes of a request body (413), and of the body a form-1 message would be sent in.
    pub max_body: usize,
    /// Seconds a code is in time, the issue second included (`until` = issue + this - 1,
    /// ruling R3 revised); also the upper bound of `expires_in`. At least 1 (0 is outside the
    /// contract and is taken as 1).
    pub code_lifetime: u64,
}

impl Limits {
    /// The production limits of `"v":2`.
    pub const V2: Limits = Limits {
        max_tokens: MAX_TOKENS,
        max_units: MAX_UNITS,
        max_players: MAX_PLAYERS,
        max_body: MAX_BODY,
        code_lifetime: CODE_LIFETIME,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Limits::V2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_values_are_the_texts() {
        let l = Limits::default();
        assert_eq!(l, Limits::V2);
        assert_eq!(l.max_tokens, 1024);
        assert_eq!(l.max_units, 200);
        assert_eq!(l.max_players, 32);
        assert_eq!(l.max_body, 32768);
        assert_eq!(l.code_lifetime, 600);
        assert_eq!(RETRY_AFTER_MAX, 86400);
        assert_eq!(RETRY_AFTER_FALLBACK, 3600);
    }
}

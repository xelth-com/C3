//! The six payloads of section 7: their values, the exact byte templates, and a strict decoder.
//!
//! Every byte string is either accepted as exactly one [`Payload`] or refused with a
//! [`PayloadError`]; an accepted byte string re-encodes to itself (the decoder ends with that
//! check). Values that this module hands out are valid by construction: the fields are private
//! and the constructors check every rule of section 7 that does not depend on a [`Limits`].

use std::collections::BTreeSet;
use std::fmt;

use crate::hex;
use crate::limits::{Limits, MIN_PLAYERS};

/// The bytes the request body adds around `P` and its escapes - section 7:
/// `{"key":"<K>","payload":"<E>","sig":"<S>"}` with `<K>` 64 and `<S>` 128 hex digits.
pub(crate) const BODY_FRAME: usize = 8 + 64 + 13 + 9 + 128 + 2;

/// The length of the request body section 7 writes for the payload `p`: the frame, `p`, and one
/// more byte for every `"` of `p` (written as `\"`).
pub fn body_len(p: &[u8]) -> usize {
    let quotes = p.iter().filter(|&&b| b == b'"').count();
    BODY_FRAME + p.len() + quotes
}

/// Why a byte string is not one of the six payloads (or why a value cannot be made).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PayloadError {
    /// At this byte offset the bytes leave every template (a wrong literal, an unknown `kind`,
    /// a byte after the end).
    Template(usize),
    /// At this offset a hex field is not lowercase hex of its length.
    BadHex(usize),
    /// At this offset an integer is not `0` or a digit `1`-`9` followed by digits.
    BadInteger(usize),
    /// At this offset an integer is larger than 2^64-1 (the rules number): malformed, ruling R9.
    IntegerTooLarge(usize),
    /// The rules number is `0` ("`<N>` an integer, 1 or more").
    RulesZero,
    /// `seen` is empty ("1 to 1024 tokens").
    NoTokens,
    /// `seen` holds more tokens than the limit.
    TooManyTokens,
    /// Two tokens of `seen` are not ascending by their bytes.
    TokensNotAscending,
    /// A token of `seen` occurs twice.
    DuplicateToken,
    /// `<U>` is larger than the limit of units.
    TooManyUnits,
    /// `<U>` is 1 or more while `<PL>` is empty ("`<PL>` is empty, and then `<U>` is `0`").
    UnitsWithoutPlayers,
    /// `<PL>` is not empty while `<U>` is 0 ("and then `<U>` is 1 to 200").
    PlayersWithoutUnits,
    /// `<PL>` holds one player ("2 to 32 players").
    OnePlayer,
    /// `<PL>` holds more players than the limit.
    TooManyPlayers,
    /// A model name does not match `^[a-z0-9][a-z0-9-]{1,63}$`.
    BadModel,
    /// Two players are not ascending by `<m>`.
    PlayersNotAscending,
    /// A model name occurs twice ("each `<m>` once").
    DuplicatePlayer,
    /// A unit number is 0 or larger than `<U>` ("unit numbers from 1 to `<U>`").
    UnitOutOfRange,
    /// Two unit numbers of one list are not ascending.
    UnitsNotAscending,
    /// A unit number occurs twice in one list.
    DuplicateUnit,
    /// A player's `lost` and `lower` share a unit.
    LostAndLower,
    /// A unit is in a `proven` list and in a `lost` or `lower` list ("never both").
    ProvenAndRefuted,
    /// A unit is in no `proven` and no `lost` list ("every unit is in the `proven` or the `lost`
    /// list of at least one player").
    UnitNotCovered,
    /// Form 1 whose request body would be longer than the limit (form 2 is sent in its place).
    BodyTooLong,
    /// The bytes parsed but do not re-encode to themselves. Unreachable by construction; kept
    /// so that "accepted re-encodes to itself" is checked, not assumed.
    NotCanonical,
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for PayloadError {}

hex_id!(
    /// A token: 16 hex on the wire (section 1, "token"). Its order is the order of its hex
    /// text's bytes, which for lowercase hex is the order of these bytes.
    Token,
    8
);
hex_id!(
    /// A case id `<C>`: 32 hex on the wire.
    CaseId,
    16
);
hex_id!(
    /// The nonce of a GitHub attempt: 32 hex on the wire.
    Nonce,
    16
);

/// A model name `<m>`: matches `^[a-z0-9][a-z0-9-]{1,63}$`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Model(String);

impl Model {
    /// Checks the pattern of section 7.
    pub fn new(m: &str) -> Result<Model, PayloadError> {
        if model_ok(m.as_bytes()) {
            Ok(Model(m.to_owned()))
        } else {
            Err(PayloadError::BadModel)
        }
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn model_ok(m: &[u8]) -> bool {
    let first_ok = matches!(m.first(), Some(b'a'..=b'z' | b'0'..=b'9'));
    (2..=64).contains(&m.len())
        && first_ok
        && m.iter()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

/// One player of a sent outcome: `{"m":"<m>","proven":[<L>],"lost":[<L>],"lower":[<L>]}`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Player {
    m: Model,
    proven: Vec<u32>,
    lost: Vec<u32>,
    lower: Vec<u32>,
}

impl Player {
    /// A player; each list is put in ascending order, and a unit twice in one list is refused.
    /// What needs the whole outcome - the range of the units (`<U>`), a unit in both `lost` and
    /// `lower`, a unit both proven and refuted, a unit no player covers - is checked by
    /// [`Outcome::new`]; a `Player` is only of use inside an [`Outcome`], so every value that
    /// reaches the wire passed both.
    pub fn new(
        m: &str,
        mut proven: Vec<u32>,
        mut lost: Vec<u32>,
        mut lower: Vec<u32>,
    ) -> Result<Player, PayloadError> {
        let m = Model::new(m)?;
        for list in [&mut proven, &mut lost, &mut lower] {
            list.sort_unstable();
            if list.windows(2).any(|w| w.first() == w.get(1)) {
                return Err(PayloadError::DuplicateUnit);
            }
        }
        Ok(Player {
            m,
            proven,
            lost,
            lower,
        })
    }

    /// The model name.
    pub fn model(&self) -> &Model {
        &self.m
    }

    /// Proven problems this model named.
    pub fn proven(&self) -> &[u32] {
        &self.proven
    }

    /// Refuted blocker or major claims it made.
    pub fn lost(&self) -> &[u32] {
        &self.lost
    }

    /// Refuted ones it named only as minor or note.
    pub fn lower(&self) -> &[u32] {
        &self.lower
    }
}

/// A sent outcome `(units, players)` (section 1). Two outcomes are equal exactly when `<U>` and
/// `<PL>` are the same bytes (section 7): the value is canonical, so `==` is that comparison.
///
/// Valid by construction except for the size limits (units, players), which are a property of
/// the version ([`Limits`]) and decide between form 1 and form 2.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Outcome {
    units: u32,
    players: Vec<Player>,
}

impl Outcome {
    /// The empty outcome `(0, [])`, which names no model.
    pub const EMPTY: Outcome = Outcome {
        units: 0,
        players: Vec::new(),
    };

    /// An outcome; the players are put in ascending order of `<m>`, then every rule of form 1
    /// that does not depend on a limit is checked.
    pub fn new(units: u32, mut players: Vec<Player>) -> Result<Outcome, PayloadError> {
        players.sort_by(|a, b| a.m.cmp(&b.m));
        let o = Outcome { units, players };
        o.check_structure()?;
        Ok(o)
    }

    /// `<U>`.
    pub fn units(&self) -> u32 {
        self.units
    }

    /// `<PL>`, ascending by `<m>`.
    pub fn players(&self) -> &[Player] {
        &self.players
    }

    /// The outcome has players (a case counts only with such an outcome, section 6 step 3).
    pub fn has_players(&self) -> bool {
        !self.players.is_empty()
    }

    /// Every rule of form 1 about `<U>` and `<PL>` except the size limits.
    fn check_structure(&self) -> Result<(), PayloadError> {
        if self.players.is_empty() {
            return if self.units == 0 {
                Ok(())
            } else {
                Err(PayloadError::UnitsWithoutPlayers)
            };
        }
        if self.units == 0 {
            return Err(PayloadError::PlayersWithoutUnits);
        }
        if self.players.len() < MIN_PLAYERS {
            return Err(PayloadError::OnePlayer);
        }
        for w in self.players.windows(2) {
            if let [a, b] = w {
                if a.m == b.m {
                    return Err(PayloadError::DuplicatePlayer);
                }
                if a.m > b.m {
                    return Err(PayloadError::PlayersNotAscending);
                }
            }
        }
        let mut proven = BTreeSet::new();
        let mut refuted = BTreeSet::new();
        let mut covered = BTreeSet::new();
        for p in &self.players {
            for list in [&p.proven, &p.lost, &p.lower] {
                check_list(list, self.units)?;
            }
            if p.lost.iter().any(|u| p.lower.binary_search(u).is_ok()) {
                return Err(PayloadError::LostAndLower);
            }
            proven.extend(p.proven.iter().copied());
            refuted.extend(p.lost.iter().chain(p.lower.iter()).copied());
            covered.extend(p.proven.iter().chain(p.lost.iter()).copied());
        }
        if proven.intersection(&refuted).next().is_some() {
            return Err(PayloadError::ProvenAndRefuted);
        }
        // Every value is in 1..=units (check_list), so `units` distinct values cover them all.
        if covered.len() != usize::try_from(self.units).unwrap_or(usize::MAX) {
            return Err(PayloadError::UnitNotCovered);
        }
        Ok(())
    }

    fn check_limits(&self, limits: &Limits) -> Result<(), PayloadError> {
        if self.units > limits.max_units {
            return Err(PayloadError::TooManyUnits);
        }
        if self.players.len() > limits.max_players {
            return Err(PayloadError::TooManyPlayers);
        }
        Ok(())
    }

    fn write(&self, out: &mut String) {
        out.push_str(",\"units\":");
        out.push_str(&self.units.to_string());
        out.push_str(",\"players\":[");
        for (i, p) in self.players.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"m\":\"");
            out.push_str(p.m.as_str());
            out.push_str("\",\"proven\":[");
            write_list(out, &p.proven);
            out.push_str("],\"lost\":[");
            write_list(out, &p.lost);
            out.push_str("],\"lower\":[");
            write_list(out, &p.lower);
            out.push_str("]}");
        }
        out.push(']');
    }

    /// `<U>` and `<PL>` as the bytes form 1 writes them (`"units":<U>,"players":[<PL>]`): the
    /// bytes whose equality is the equality of two outcomes.
    pub fn wire_bytes(&self) -> Vec<u8> {
        let mut s = String::new();
        self.write(&mut s);
        let s = s.strip_prefix(',').unwrap_or(&s).to_owned();
        s.into_bytes()
    }
}

fn check_list(list: &[u32], units: u32) -> Result<(), PayloadError> {
    for &u in list {
        if u == 0 || u > units {
            return Err(PayloadError::UnitOutOfRange);
        }
    }
    for w in list.windows(2) {
        if let [a, b] = w {
            if a == b {
                return Err(PayloadError::DuplicateUnit);
            }
            if a > b {
                return Err(PayloadError::UnitsNotAscending);
            }
        }
    }
    Ok(())
}

fn write_list(out: &mut String, list: &[u32]) {
    for (i, u) in list.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&u.to_string());
    }
}

/// What a case message carries besides its case id and rules number.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CaseContent {
    /// Form 1: the tokens `S` (ascending, no duplicates, at least one) and the sent outcome.
    Seen {
        /// `seen`.
        seen: BTreeSet<Token>,
        /// `units` and `players`.
        outcome: Outcome,
    },
    /// Form 2: `"over":true`.
    Over,
}

/// A case message: form 1 or form 2.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CaseMessage {
    case: CaseId,
    rules: u64,
    content: CaseContent,
}

impl CaseMessage {
    /// The message a snapshot is sent as (section 7, form 2): form 1, or the `over` form when
    /// form 1 would need more tokens, units or players than the limits allow or its body would
    /// be longer than the limit. `seen` must hold at least one token and `rules` must be 1 or
    /// more - a value that breaks these is not a snapshot at all and is refused.
    pub fn snapshot(
        case: CaseId,
        rules: u64,
        seen: BTreeSet<Token>,
        outcome: Outcome,
        limits: &Limits,
    ) -> Result<CaseMessage, PayloadError> {
        match CaseMessage::seen(case, rules, seen, outcome, limits) {
            Ok(m) => Ok(m),
            Err(
                PayloadError::TooManyTokens
                | PayloadError::TooManyUnits
                | PayloadError::TooManyPlayers
                | PayloadError::BodyTooLong,
            ) => CaseMessage::over(case, rules),
            Err(e) => Err(e),
        }
    }

    /// Form 1, strictly: refused when it breaks any rule, a limit included.
    pub fn seen(
        case: CaseId,
        rules: u64,
        seen: BTreeSet<Token>,
        outcome: Outcome,
        limits: &Limits,
    ) -> Result<CaseMessage, PayloadError> {
        if rules == 0 {
            return Err(PayloadError::RulesZero);
        }
        if seen.is_empty() {
            return Err(PayloadError::NoTokens);
        }
        if seen.len() > limits.max_tokens {
            return Err(PayloadError::TooManyTokens);
        }
        outcome.check_limits(limits)?;
        let m = CaseMessage {
            case,
            rules,
            content: CaseContent::Seen { seen, outcome },
        };
        if body_len(&Payload::Case(m.clone()).encode()) > limits.max_body {
            return Err(PayloadError::BodyTooLong);
        }
        Ok(m)
    }

    /// Form 2.
    pub fn over(case: CaseId, rules: u64) -> Result<CaseMessage, PayloadError> {
        if rules == 0 {
            return Err(PayloadError::RulesZero);
        }
        Ok(CaseMessage {
            case,
            rules,
            content: CaseContent::Over,
        })
    }

    /// `<C>`.
    pub fn case(&self) -> CaseId {
        self.case
    }

    /// `<N>`.
    pub fn rules(&self) -> u64 {
        self.rules
    }

    /// Form 1's tokens and outcome, or `over`.
    pub fn content(&self) -> &CaseContent {
        &self.content
    }
}

/// The kind of a request, as `"kind"` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RequestKind {
    /// Forms 1 and 2.
    Case,
    /// Form 3.
    Forget,
    /// Form 4.
    Link,
    /// Form 5.
    LinkStatus,
    /// Form 6.
    Unlink,
}

/// One of the six payloads of section 7.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Payload {
    /// Forms 1 and 2.
    Case(CaseMessage),
    /// Form 3: `{"v":2,"kind":"forget"}`.
    Forget,
    /// Form 4: `{"v":2,"kind":"link","nonce":"<32 hex>"}`.
    Link(Nonce),
    /// Form 5: `{"v":2,"kind":"link_status","nonce":"<32 hex>"}`.
    LinkStatus(Nonce),
    /// Form 6: `{"v":2,"kind":"unlink"}`.
    Unlink,
}

const HEAD: &[u8] = b"{\"v\":2,\"kind\":\"";

impl Payload {
    /// The kind of request.
    pub fn kind(&self) -> RequestKind {
        match self {
            Payload::Case(_) => RequestKind::Case,
            Payload::Forget => RequestKind::Forget,
            Payload::Link(_) => RequestKind::Link,
            Payload::LinkStatus(_) => RequestKind::LinkStatus,
            Payload::Unlink => RequestKind::Unlink,
        }
    }

    /// The rules number, for a case message.
    pub fn rules(&self) -> Option<u64> {
        match self {
            Payload::Case(m) => Some(m.rules),
            _ => None,
        }
    }

    /// `P`, byte for byte as section 7 writes it.
    pub fn encode(&self) -> Vec<u8> {
        let mut s = String::from("{\"v\":2,\"kind\":\"");
        match self {
            Payload::Case(m) => {
                s.push_str("case\",\"case\":\"");
                s.push_str(&m.case.to_hex());
                s.push_str("\",\"rules\":");
                s.push_str(&m.rules.to_string());
                match &m.content {
                    CaseContent::Over => s.push_str(",\"over\":true}"),
                    CaseContent::Seen { seen, outcome } => {
                        s.push_str(",\"seen\":[");
                        for (i, t) in seen.iter().enumerate() {
                            if i > 0 {
                                s.push(',');
                            }
                            s.push('"');
                            s.push_str(&t.to_hex());
                            s.push('"');
                        }
                        s.push(']');
                        outcome.write(&mut s);
                        s.push('}');
                    }
                }
            }
            Payload::Forget => s.push_str("forget\"}"),
            Payload::Link(n) => {
                s.push_str("link\",\"nonce\":\"");
                s.push_str(&n.to_hex());
                s.push_str("\"}");
            }
            Payload::LinkStatus(n) => {
                s.push_str("link_status\",\"nonce\":\"");
                s.push_str(&n.to_hex());
                s.push_str("\"}");
            }
            Payload::Unlink => s.push_str("unlink\"}"),
        }
        s.into_bytes()
    }

    /// Reads `P`: exactly one of the six forms with every rule of section 7 kept under
    /// `limits`, or the reason it is not. An accepted `p` re-encodes to itself.
    pub fn decode(p: &[u8], limits: &Limits) -> Result<Payload, PayloadError> {
        let mut c = Cur { s: p, i: 0 };
        c.lit(HEAD)?;
        let payload = if c.eat(b"case\"") {
            Payload::Case(decode_case(&mut c, limits)?)
        } else if c.eat(b"forget\"}") {
            Payload::Forget
        } else if c.eat(b"link\",\"nonce\":\"") {
            let n = c.hex::<16>()?;
            c.lit(b"\"}")?;
            Payload::Link(Nonce(n))
        } else if c.eat(b"link_status\",\"nonce\":\"") {
            let n = c.hex::<16>()?;
            c.lit(b"\"}")?;
            Payload::LinkStatus(Nonce(n))
        } else if c.eat(b"unlink\"}") {
            Payload::Unlink
        } else {
            return Err(PayloadError::Template(c.i));
        };
        if c.i != p.len() {
            return Err(PayloadError::Template(c.i));
        }
        if let Payload::Case(m) = &payload {
            if matches!(m.content, CaseContent::Seen { .. }) && body_len(p) > limits.max_body {
                return Err(PayloadError::BodyTooLong);
            }
        }
        if payload.encode() != p {
            return Err(PayloadError::NotCanonical);
        }
        Ok(payload)
    }
}

fn decode_case(c: &mut Cur<'_>, limits: &Limits) -> Result<CaseMessage, PayloadError> {
    c.lit(b",\"case\":\"")?;
    let case = CaseId(c.hex::<16>()?);
    c.lit(b"\",\"rules\":")?;
    let rules = c.int()?;
    if rules == 0 {
        return Err(PayloadError::RulesZero);
    }
    if c.eat(b",\"over\":true}") {
        return Ok(CaseMessage {
            case,
            rules,
            content: CaseContent::Over,
        });
    }
    c.lit(b",\"seen\":[")?;
    let mut seen = BTreeSet::new();
    let mut last: Option<Token> = None;
    if c.peek() == Some(b']') {
        return Err(PayloadError::NoTokens);
    }
    loop {
        c.lit(b"\"")?;
        let t = Token(c.hex::<8>()?);
        c.lit(b"\"")?;
        if let Some(prev) = last {
            if t == prev {
                return Err(PayloadError::DuplicateToken);
            }
            if t < prev {
                return Err(PayloadError::TokensNotAscending);
            }
        }
        last = Some(t);
        seen.insert(t);
        if seen.len() > limits.max_tokens {
            return Err(PayloadError::TooManyTokens);
        }
        if !c.eat(b",") {
            break;
        }
    }
    c.lit(b"]")?;
    c.lit(b",\"units\":")?;
    let units = c.int()?;
    let units = u32::try_from(units).map_err(|_| PayloadError::TooManyUnits)?;
    if units > limits.max_units {
        return Err(PayloadError::TooManyUnits);
    }
    c.lit(b",\"players\":[")?;
    let mut players = Vec::new();
    if !c.eat(b"]") {
        loop {
            players.push(decode_player(c, units)?);
            if players.len() > limits.max_players {
                return Err(PayloadError::TooManyPlayers);
            }
            if !c.eat(b",") {
                break;
            }
        }
        c.lit(b"]")?;
    }
    c.lit(b"}")?;
    let outcome = Outcome { units, players };
    outcome.check_structure()?;
    Ok(CaseMessage {
        case,
        rules,
        content: CaseContent::Seen { seen, outcome },
    })
}

fn decode_player(c: &mut Cur<'_>, units: u32) -> Result<Player, PayloadError> {
    c.lit(b"{\"m\":\"")?;
    let start = c.i;
    while let Some(b'a'..=b'z' | b'0'..=b'9' | b'-') = c.peek() {
        c.i += 1;
    }
    let m = c.s.get(start..c.i).unwrap_or(&[]);
    if !model_ok(m) {
        // A byte the pattern does not allow, or a wrong length; when the name ends at its
        // quote this is a bad model name, otherwise the template is left.
        return Err(if c.peek() == Some(b'"') {
            PayloadError::BadModel
        } else {
            PayloadError::Template(c.i)
        });
    }
    let m = Model(String::from_utf8_lossy(m).into_owned());
    c.lit(b"\",\"proven\":[")?;
    let proven = c.list(units)?;
    c.lit(b"],\"lost\":[")?;
    let lost = c.list(units)?;
    c.lit(b"],\"lower\":[")?;
    let lower = c.list(units)?;
    c.lit(b"]}")?;
    Ok(Player {
        m,
        proven,
        lost,
        lower,
    })
}

struct Cur<'a> {
    s: &'a [u8],
    i: usize,
}

impl Cur<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    /// Consumes `lit` if the bytes at the cursor are it.
    fn eat(&mut self, lit: &[u8]) -> bool {
        let end = self.i.saturating_add(lit.len());
        if self.s.get(self.i..end) == Some(lit) {
            self.i = end;
            true
        } else {
            false
        }
    }

    /// Consumes `lit` or names the first offset where the bytes differ.
    fn lit(&mut self, lit: &[u8]) -> Result<(), PayloadError> {
        for (k, want) in lit.iter().enumerate() {
            if self.s.get(self.i + k) != Some(want) {
                return Err(PayloadError::Template(self.i + k));
            }
        }
        self.i += lit.len();
        Ok(())
    }

    fn hex<const N: usize>(&mut self) -> Result<[u8; N], PayloadError> {
        let end = self.i.saturating_add(2 * N);
        let text = self.s.get(self.i..end).unwrap_or(&[]);
        match hex::decode_lower::<N>(text) {
            Some(v) => {
                self.i = end;
                Ok(v)
            }
            None => {
                // The first byte that is not a lowercase hex digit (or the end).
                let bad = text
                    .iter()
                    .position(|&b| hex::lower_digit(b).is_none())
                    .unwrap_or(text.len());
                Err(PayloadError::BadHex(self.i + bad))
            }
        }
    }

    /// `0`, or a digit `1`-`9` followed by digits; no sign, no leading zero, no exponent.
    fn int(&mut self) -> Result<u64, PayloadError> {
        let start = self.i;
        let mut v: u64 = 0;
        while let Some(d @ b'0'..=b'9') = self.peek() {
            v = v
                .checked_mul(10)
                .and_then(|v| v.checked_add(u64::from(d - b'0')))
                .ok_or(PayloadError::IntegerTooLarge(start))?;
            self.i += 1;
        }
        let len = self.i - start;
        if len == 0 || (len > 1 && self.s.get(start) == Some(&b'0')) {
            return Err(PayloadError::BadInteger(start));
        }
        Ok(v)
    }

    /// `<L>`: unit numbers from 1 to `units`, ascending, no duplicates, possibly empty; the
    /// cursor is after `[` and stays before `]`.
    fn list(&mut self, units: u32) -> Result<Vec<u32>, PayloadError> {
        let mut out: Vec<u32> = Vec::new();
        if self.peek() == Some(b']') {
            return Ok(out);
        }
        loop {
            let v = self.int()?;
            let v = u32::try_from(v).map_err(|_| PayloadError::UnitOutOfRange)?;
            if v == 0 || v > units {
                return Err(PayloadError::UnitOutOfRange);
            }
            if let Some(&prev) = out.last() {
                if v == prev {
                    return Err(PayloadError::DuplicateUnit);
                }
                if v < prev {
                    return Err(PayloadError::UnitsNotAscending);
                }
            }
            out.push(v);
            if !self.eat(b",") {
                break;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(n: u64) -> Token {
        Token(n.to_be_bytes())
    }

    fn two_players() -> Outcome {
        Outcome::new(
            2,
            vec![
                Player::new("model-b", vec![1], vec![], vec![]).unwrap(),
                Player::new("model-a", vec![], vec![2], vec![]).unwrap(),
            ],
        )
        .unwrap()
    }

    fn form1(seen: &[u64], outcome: Outcome) -> Payload {
        Payload::Case(
            CaseMessage::seen(
                CaseId([7; 16]),
                3,
                seen.iter().map(|&n| tok(n)).collect(),
                outcome,
                &Limits::V2,
            )
            .unwrap(),
        )
    }

    #[test]
    fn the_six_templates_byte_for_byte() {
        let c = "07".repeat(16);
        let p = form1(&[2, 1], two_players()).encode();
        let want = format!(
            "{{\"v\":2,\"kind\":\"case\",\"case\":\"{c}\",\"rules\":3,\"seen\":[\"0000000000000001\",\"0000000000000002\"],\"units\":2,\"players\":[{{\"m\":\"model-a\",\"proven\":[],\"lost\":[2],\"lower\":[]}},{{\"m\":\"model-b\",\"proven\":[1],\"lost\":[],\"lower\":[]}}]}}"
        );
        assert_eq!(String::from_utf8(p).unwrap(), want);
        let empty = form1(&[1], Outcome::EMPTY).encode();
        assert_eq!(
            String::from_utf8(empty).unwrap(),
            format!("{{\"v\":2,\"kind\":\"case\",\"case\":\"{c}\",\"rules\":3,\"seen\":[\"0000000000000001\"],\"units\":0,\"players\":[]}}")
        );
        let over = Payload::Case(CaseMessage::over(CaseId([7; 16]), 12).unwrap()).encode();
        assert_eq!(
            String::from_utf8(over).unwrap(),
            format!("{{\"v\":2,\"kind\":\"case\",\"case\":\"{c}\",\"rules\":12,\"over\":true}}")
        );
        assert_eq!(Payload::Forget.encode(), b"{\"v\":2,\"kind\":\"forget\"}");
        let n = "ab".repeat(16);
        assert_eq!(
            String::from_utf8(Payload::Link(Nonce([0xab; 16])).encode()).unwrap(),
            format!("{{\"v\":2,\"kind\":\"link\",\"nonce\":\"{n}\"}}")
        );
        assert_eq!(
            String::from_utf8(Payload::LinkStatus(Nonce([0xab; 16])).encode()).unwrap(),
            format!("{{\"v\":2,\"kind\":\"link_status\",\"nonce\":\"{n}\"}}")
        );
        assert_eq!(Payload::Unlink.encode(), b"{\"v\":2,\"kind\":\"unlink\"}");
    }

    #[test]
    fn decode_is_the_inverse_of_encode() {
        for p in [
            form1(&[1, 5, 9], two_players()),
            form1(&[3], Outcome::EMPTY),
            Payload::Case(CaseMessage::over(CaseId([0; 16]), 1).unwrap()),
            Payload::Case(CaseMessage::over(CaseId([0; 16]), u64::MAX).unwrap()),
            Payload::Forget,
            Payload::Link(Nonce([1; 16])),
            Payload::LinkStatus(Nonce([0xfe; 16])),
            Payload::Unlink,
        ] {
            let bytes = p.encode();
            assert_eq!(Payload::decode(&bytes, &Limits::V2), Ok(p.clone()));
        }
    }

    fn refuse(text: &str) -> PayloadError {
        Payload::decode(text.as_bytes(), &Limits::V2).unwrap_err()
    }

    fn case_with(tail: &str) -> String {
        format!(
            "{{\"v\":2,\"kind\":\"case\",\"case\":\"{}\",\"rules\":1,{tail}}}",
            "0".repeat(32)
        )
    }

    const T1: &str = "\"0000000000000001\"";
    const T2: &str = "\"0000000000000002\"";

    #[test]
    fn named_refusals() {
        assert_eq!(
            refuse("{\"v\":2,\"kind\":\"nope\"}"),
            PayloadError::Template(15)
        );
        assert_eq!(
            refuse("{\"v\":3,\"kind\":\"forget\"}"),
            PayloadError::Template(5)
        );
        assert_eq!(
            refuse("{\"v\":2,\"kind\":\"forget\"} "),
            PayloadError::Template(23)
        );
        assert_eq!(
            refuse("{\"v\":2,\"kind\":\"forget\" }"),
            PayloadError::Template(15)
        );
        assert!(matches!(
            refuse(&format!(
                "{{\"v\":2,\"kind\":\"link\",\"nonce\":\"{}\"}}",
                "A".repeat(32)
            )),
            PayloadError::BadHex(_)
        ));
        assert!(matches!(
            refuse(&format!(
                "{{\"v\":2,\"kind\":\"link\",\"nonce\":\"{}\"}}",
                "a".repeat(31)
            )),
            PayloadError::BadHex(_)
        ));
        let rules = |n: &str| {
            format!(
                "{{\"v\":2,\"kind\":\"case\",\"case\":\"{}\",\"rules\":{n},\"over\":true}}",
                "0".repeat(32)
            )
        };
        assert_eq!(refuse(&rules("0")), PayloadError::RulesZero);
        assert!(matches!(refuse(&rules("01")), PayloadError::BadInteger(_)));
        assert!(matches!(refuse(&rules("")), PayloadError::BadInteger(_)));
        assert!(matches!(refuse(&rules("-1")), PayloadError::BadInteger(_)));
        assert!(matches!(refuse(&rules("+1")), PayloadError::BadInteger(_)));
        assert!(matches!(refuse(&rules("1e2")), PayloadError::Template(_)));
        assert!(matches!(refuse(&rules("1.0")), PayloadError::Template(_)));
        assert!(matches!(
            refuse(&rules("18446744073709551616")),
            PayloadError::IntegerTooLarge(_)
        ));
        assert!(Payload::decode(rules("18446744073709551615").as_bytes(), &Limits::V2).is_ok());
        assert!(matches!(
            refuse(&rules("1,\"over\":false")),
            PayloadError::Template(_)
        ));

        let p = |seen: &str, units: &str, players: &str| {
            case_with(&format!(
                "\"seen\":[{seen}],\"units\":{units},\"players\":[{players}]"
            ))
        };
        let pl = |m: &str, a: &str, b: &str, c: &str| {
            format!("{{\"m\":\"{m}\",\"proven\":[{a}],\"lost\":[{b}],\"lower\":[{c}]}}")
        };
        assert_eq!(refuse(&p("", "0", "")), PayloadError::NoTokens);
        assert_eq!(
            refuse(&p(&format!("{T2},{T1}"), "0", "")),
            PayloadError::TokensNotAscending
        );
        assert_eq!(
            refuse(&p(&format!("{T1},{T1}"), "0", "")),
            PayloadError::DuplicateToken
        );
        assert_eq!(refuse(&p(T1, "1", "")), PayloadError::UnitsWithoutPlayers);
        let ab = format!("{},{}", pl("aa", "1", "", ""), pl("bb", "", "", ""));
        assert_eq!(refuse(&p(T1, "0", &ab)), PayloadError::UnitOutOfRange);
        assert_eq!(
            refuse(&p(
                T1,
                "0",
                &format!("{},{}", pl("aa", "", "", ""), pl("bb", "", "", ""))
            )),
            PayloadError::PlayersWithoutUnits
        );
        assert_eq!(
            refuse(&p(T1, "1", &pl("aa", "1", "", ""))),
            PayloadError::OnePlayer
        );
        assert_eq!(
            refuse(&p(
                T1,
                "1",
                &format!("{},{}", pl("bb", "1", "", ""), pl("aa", "", "", ""))
            )),
            PayloadError::PlayersNotAscending
        );
        assert_eq!(
            refuse(&p(
                T1,
                "1",
                &format!("{},{}", pl("aa", "1", "", ""), pl("aa", "", "", ""))
            )),
            PayloadError::DuplicatePlayer
        );
        for bad in ["a", "-a", "Aa", "a_b", &"a".repeat(65)] {
            let r = refuse(&p(
                T1,
                "1",
                &format!("{},{}", pl(bad, "1", "", ""), pl("zz", "", "", "")),
            ));
            assert!(
                matches!(r, PayloadError::BadModel | PayloadError::Template(_)),
                "{bad}: {r:?}"
            );
        }
        assert!(Payload::decode(
            p(
                T1,
                "1",
                &format!(
                    "{},{}",
                    pl("0-", "", "", ""),
                    pl(&"a".repeat(64), "1", "", "")
                )
            )
            .as_bytes(),
            &Limits::V2
        )
        .is_ok());
        assert_eq!(
            refuse(&p(
                T1,
                "2",
                &format!("{},{}", pl("aa", "2,1", "", ""), pl("bb", "", "", ""))
            )),
            PayloadError::UnitsNotAscending
        );
        assert_eq!(
            refuse(&p(
                T1,
                "2",
                &format!("{},{}", pl("aa", "1,1", "", ""), pl("bb", "2", "", ""))
            )),
            PayloadError::DuplicateUnit
        );
        assert_eq!(
            refuse(&p(
                T1,
                "2",
                &format!("{},{}", pl("aa", "1,3", "", ""), pl("bb", "2", "", ""))
            )),
            PayloadError::UnitOutOfRange
        );
        assert_eq!(
            refuse(&p(
                T1,
                "2",
                &format!("{},{}", pl("aa", "0", "", ""), pl("bb", "2", "", ""))
            )),
            PayloadError::UnitOutOfRange
        );
        assert_eq!(
            refuse(&p(
                T1,
                "1",
                &format!("{},{}", pl("aa", "", "1", "1"), pl("bb", "", "", ""))
            )),
            PayloadError::LostAndLower
        );
        assert_eq!(
            refuse(&p(
                T1,
                "1",
                &format!("{},{}", pl("aa", "1", "", ""), pl("bb", "", "", "1"))
            )),
            PayloadError::ProvenAndRefuted
        );
        assert_eq!(
            refuse(&p(
                T1,
                "1",
                &format!("{},{}", pl("aa", "1", "", ""), pl("bb", "", "1", ""))
            )),
            PayloadError::ProvenAndRefuted
        );
        assert_eq!(
            refuse(&p(
                T1,
                "2",
                &format!("{},{}", pl("aa", "1", "", ""), pl("bb", "", "", "2"))
            )),
            PayloadError::UnitNotCovered
        );
        // A unit refuted by one player and named lower by another is fine; so is a unit
        // proven by two players.
        assert!(Payload::decode(
            p(
                T1,
                "2",
                &format!("{},{}", pl("aa", "1", "2", ""), pl("bb", "1", "", "2"))
            )
            .as_bytes(),
            &Limits::V2
        )
        .is_ok());
    }

    #[test]
    fn outcome_constructor_sorts_and_checks() {
        let a = Outcome::new(
            3,
            vec![
                Player::new("zz", vec![3, 1], vec![], vec![]).unwrap(),
                Player::new("aa", vec![], vec![2], vec![]).unwrap(),
            ],
        )
        .unwrap();
        assert_eq!(a.players()[0].model().as_str(), "aa");
        assert_eq!(a.players()[1].proven(), &[1, 3]);
        assert_eq!(
            Player::new("aa", vec![1, 1], vec![], vec![]),
            Err(PayloadError::DuplicateUnit)
        );
        assert_eq!(Outcome::new(0, vec![]), Ok(Outcome::EMPTY));
        assert_eq!(
            Outcome::new(1, vec![]),
            Err(PayloadError::UnitsWithoutPlayers)
        );
        assert_eq!(
            a.wire_bytes(),
            b"\"units\":3,\"players\":[{\"m\":\"aa\",\"proven\":[],\"lost\":[2],\"lower\":[]},{\"m\":\"zz\",\"proven\":[1,3],\"lost\":[],\"lower\":[]}]"
        );
    }

    #[test]
    fn outcome_equality_is_byte_equality() {
        let outs = [
            Outcome::EMPTY,
            two_players(),
            Outcome::new(
                2,
                vec![
                    Player::new("model-a", vec![], vec![2], vec![]).unwrap(),
                    Player::new("model-b", vec![1], vec![], vec![]).unwrap(),
                ],
            )
            .unwrap(),
            Outcome::new(
                2,
                vec![
                    Player::new("model-a", vec![], vec![2], vec![]).unwrap(),
                    Player::new("model-b", vec![1], vec![], vec![2]).unwrap(),
                ],
            )
            .unwrap(),
        ];
        for a in &outs {
            for b in &outs {
                assert_eq!(a == b, a.wire_bytes() == b.wire_bytes());
            }
        }
    }

    #[test]
    fn body_len_counts_the_frame_and_the_escapes() {
        let p = Payload::Forget.encode();
        // {"key":"<64>","payload":"{\"v\":2,\"kind\":\"forget\"}","sig":"<128>"}
        let body = format!(
            "{{\"key\":\"{}\",\"payload\":\"{}\",\"sig\":\"{}\"}}",
            "0".repeat(64),
            String::from_utf8(p.clone()).unwrap().replace('"', "\\\""),
            "0".repeat(128)
        );
        assert_eq!(body_len(&p), body.len());
    }
}

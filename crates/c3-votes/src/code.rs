//! The code of a GitHub attempt (section 7, "The code"): eight characters of `A`-`Z` without
//! `I` and `O` and of `2`-`9` (40 bits), written as two groups of four with a hyphen.

use std::fmt;

/// The 32 characters of a code. The order is this crate's choice for [`Code::from_bits`]; the
/// text fixes only the set.
pub const CODE_ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// A code: eight characters of [`CODE_ALPHABET`], uppercase.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Code([u8; 8]);

fn in_alphabet(c: u8) -> bool {
    CODE_ALPHABET.contains(&c)
}

impl Code {
    /// The code of 40 random bits (the low 40 of `bits`; the rest are ignored), five bits per
    /// character. The hub draws the bits; this crate has no randomness.
    pub fn from_bits(bits: u64) -> Code {
        let mut out = [b'2'; 8];
        for (i, slot) in out.iter_mut().enumerate() {
            let shift = 35 - 5 * i;
            let k = usize::try_from((bits >> shift) & 0x1f).unwrap_or(0);
            *slot = CODE_ALPHABET.get(k).copied().unwrap_or(b'2');
        }
        Code(out)
    }

    /// The code as it is written on the wire (`code` of a `link` answer): exactly
    /// `XXXX-XXXX`, uppercase. `None` for anything else.
    pub fn parse_written(text: &str) -> Option<Code> {
        let b = text.as_bytes();
        if b.len() != 9 || b.get(4) != Some(&b'-') {
            return None;
        }
        let mut out = [0u8; 8];
        for (slot, &c) in out.iter_mut().zip(b.iter().take(4).chain(b.iter().skip(5))) {
            if !in_alphabet(c) {
                return None;
            }
            *slot = c;
        }
        Some(Code(out))
    }

    /// The code a person typed (row H6): "the hub compares what was typed without regard to
    /// case and the hyphen".
    ///
    /// Ruling R8: case and hyphens, wherever they stand, are disregarded; white space is not.
    /// So every `-` is dropped, ASCII letters are compared as uppercase, and nothing else is
    /// dropped (white space makes no match).
    pub fn from_typed(text: &str) -> Option<Code> {
        let mut out = [0u8; 8];
        let mut n = 0usize;
        for c in text.bytes().filter(|&c| c != b'-') {
            let c = c.to_ascii_uppercase();
            if !in_alphabet(c) {
                return None;
            }
            *out.get_mut(n)? = c;
            n += 1;
        }
        if n == 8 {
            Some(Code(out))
        } else {
            None
        }
    }

    /// `XXXX-XXXX`.
    pub fn written(&self) -> String {
        let mut s = String::with_capacity(9);
        for (i, &c) in self.0.iter().enumerate() {
            if i == 4 {
                s.push('-');
            }
            s.push(char::from(c));
        }
        s
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Code({})", self.written())
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.written())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn alphabet_is_the_texts() {
        let want: Vec<u8> = (b'A'..=b'Z')
            .filter(|c| *c != b'I' && *c != b'O')
            .chain(b'2'..=b'9')
            .collect();
        let mut got = CODE_ALPHABET.to_vec();
        got.sort_unstable();
        let mut w = want.clone();
        w.sort_unstable();
        assert_eq!(got, w);
        assert_eq!(got.len(), 32);
    }

    #[test]
    fn forty_bits_give_distinct_codes() {
        let mut seen = BTreeSet::new();
        for bits in [0u64, 1, 31, 32, (1 << 40) - 1, 1 << 39, 0x12_3456_789a] {
            let c = Code::from_bits(bits);
            assert!(seen.insert(c));
            assert_eq!(Code::parse_written(&c.written()), Some(c));
        }
        // Bits above 40 are ignored.
        assert_eq!(Code::from_bits(1 << 40), Code::from_bits(0));
        assert_eq!(Code::from_bits(0).written(), "2222-2222");
        assert_eq!(Code::from_bits((1 << 40) - 1).written(), "ZZZZ-ZZZZ");
    }

    #[test]
    fn written_and_typed() {
        let c = Code::parse_written("ABCD-EF23").unwrap();
        assert_eq!(c.to_string(), "ABCD-EF23");
        for bad in [
            "abcd-ef23",
            "ABCDEF23",
            "ABCD-EF2",
            "ABCD_EF23",
            "ABCI-EF23",
            "ABC1-EF23",
            "ABCD-EF23 ",
        ] {
            assert_eq!(Code::parse_written(bad), None, "{bad}");
        }
        for typed in [
            "ABCD-EF23",
            "abcd-ef23",
            "abcdef23",
            "AbCd-Ef23",
            "a-b-c-d-e-f-2-3",
            "-ABCDEF23-",
        ] {
            assert_eq!(Code::from_typed(typed), Some(c), "{typed}");
        }
        for bad in [
            "ABCD EF23",
            " ABCD-EF23",
            "ABCD-EF2",
            "ABCD-EF234",
            "ABCI-EF23",
            "ABCD\u{2010}EF23",
            "",
        ] {
            assert_eq!(Code::from_typed(bad), None, "{bad}");
        }
    }
}

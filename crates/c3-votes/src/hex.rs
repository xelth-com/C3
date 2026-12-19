//! Lowercase hex. Section 1: "Hex is lowercase everywhere, on the wire too."

const DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Writes `bytes` as lowercase hex.
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 0x0f)]));
    }
    out
}

/// The value of one lowercase hex digit; `None` for anything else (uppercase included).
pub(crate) fn lower_digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

/// Decodes exactly `N` bytes from exactly `2 * N` lowercase hex digits; `None` for any other
/// input (a wrong length, an uppercase digit, any other byte).
pub fn decode_lower<const N: usize>(text: &[u8]) -> Option<[u8; N]> {
    if text.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (slot, pair) in out.iter_mut().zip(text.chunks_exact(2)) {
        let (hi, lo) = match pair {
            [hi, lo] => (lower_digit(*hi)?, lower_digit(*lo)?),
            _ => return None,
        };
        *slot = (hi << 4) | lo;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_case() {
        let b = [0x00u8, 0x9f, 0xa0, 0xff];
        assert_eq!(encode(&b), "009fa0ff");
        assert_eq!(decode_lower::<4>(b"009fa0ff"), Some(b));
        assert_eq!(decode_lower::<4>(b"009FA0FF"), None);
        assert_eq!(decode_lower::<4>(b"009fa0f"), None);
        assert_eq!(decode_lower::<4>(b"009fa0fg"), None);
        assert_eq!(decode_lower::<0>(b""), Some([]));
    }
}

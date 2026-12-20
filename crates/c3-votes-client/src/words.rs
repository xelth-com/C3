//! The key and the words derived from it (section 1, "key", "mark", "token", "snapshot").
//!
//! - Voter id = the first 32 hex of `SHA-256("c3-arena-voter-v1\n" || public key)`
//!   ([`c3_votes::voter_id`]).
//! - `mac` = `SHA-256("c3-arena-mac-v1\n" || seed)`.
//! - Every derived value is the first n hex of `HMAC-SHA256(mac, ...)` over exactly the bytes
//!   written: mark (32 hex, `"mark\n" || consult_id`), case id (32 hex, `"case\n" || digest`),
//!   token (16 hex, `"token\n" || digest || "\n" || canonical text`).
//! - A message is signed over `c3-arena-v2\n` followed by the payload (section 7).
//!
//! HMAC-SHA256 is written here over `sha2` (RFC 2104): the key, 32 bytes, is shorter than SHA-256's
//! block, so it is padded with zeros to 64 bytes.

use std::fmt;

use c3_votes::{
    encode_body, message_name, signed_bytes, voter_id, CaseId, Name, Payload, Token, VoterId,
};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

/// The prefix of `mac` (section 1).
pub const MAC_PREFIX: &[u8] = b"c3-arena-mac-v1\n";

/// One key: the seed of `arena.key` or `arena.key.retiring` and what follows from it. Its
/// `Debug` shows the voter id only - never the seed nor `mac` (K21).
#[derive(Clone)]
pub struct Key {
    signing: SigningKey,
    public: [u8; 32],
    voter: VoterId,
    mac: [u8; 32],
}

/// A message as C3 POSTs it: the request body of section 7, the name of its payload and the
/// signature in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    /// The request body, byte for byte (`{"key":"<K>","payload":"<E>","sig":"<S>"}`).
    pub body: Vec<u8>,
    /// The name: hex of `SHA-256(P)`.
    pub name: Name,
    /// The signature `<S>` over `c3-arena-v2\n || P`.
    pub sig: [u8; 64],
}

impl Key {
    /// The key of a seed (the 32 bytes the key file holds as 64 hex).
    pub fn from_seed(seed: [u8; 32]) -> Key {
        let signing = SigningKey::from_bytes(&seed);
        let public = signing.verifying_key().to_bytes();
        let mut h = Sha256::new();
        h.update(MAC_PREFIX);
        h.update(seed);
        Key {
            signing,
            public,
            voter: voter_id(&public),
            mac: h.finalize().into(),
        }
    }

    /// The Ed25519 public key `<K>`.
    pub fn public_key(&self) -> [u8; 32] {
        self.public
    }

    /// The voter id.
    pub fn voter(&self) -> VoterId {
        self.voter
    }

    /// `mac` - the key of every derived value. Secret like the seed: never printed.
    pub fn mac(&self) -> [u8; 32] {
        self.mac
    }

    /// The mark of a consultation: 32 hex of `HMAC(mac, "mark\n" || consult_id)`, the
    /// `consult_id` as section 8 takes a string (white space at both ends removed).
    pub fn mark(&self, consult_id: &str) -> String {
        let mut msg = b"mark\n".to_vec();
        msg.extend_from_slice(consult_id.trim().as_bytes());
        let mac = hmac(&self.mac, &msg);
        c3_votes::hex::encode(mac.get(..16).unwrap_or(&mac))
    }

    /// The case id `C`: 32 hex of `HMAC(mac, "case\n" || case digest)`, the digest as its 64
    /// hex characters.
    pub fn case_id(&self, digest_hex: &str) -> CaseId {
        let mut msg = b"case\n".to_vec();
        msg.extend_from_slice(digest_hex.as_bytes());
        let mac = hmac(&self.mac, &msg);
        let mut id = [0u8; 16];
        id.copy_from_slice(mac.get(..16).unwrap_or(&[0u8; 16]));
        CaseId(id)
    }

    /// A token: 16 hex of `HMAC(mac, "token\n" || case digest || "\n" || canonical text)`.
    pub fn token(&self, digest_hex: &str, canonical: &[u8]) -> Token {
        let mut msg = b"token\n".to_vec();
        msg.extend_from_slice(digest_hex.as_bytes());
        msg.push(b'\n');
        msg.extend_from_slice(canonical);
        let mac = hmac(&self.mac, &msg);
        let mut t = [0u8; 8];
        t.copy_from_slice(mac.get(..8).unwrap_or(&[0u8; 8]));
        Token(t)
    }

    /// The signature over `c3-arena-v2\n` followed by `p`.
    pub fn sign_bytes(&self, p: &[u8]) -> [u8; 64] {
        self.signing.sign(&signed_bytes(p)).to_bytes()
    }

    /// A payload signed with this key: the request body, the name and the signature.
    pub fn sign(&self, payload: &Payload) -> Signed {
        let p = payload.encode();
        let sig = self.sign_bytes(&p);
        Signed {
            body: encode_body(&self.public, payload, &sig),
            name: message_name(&p),
            sig,
        }
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Key")
            .field("voter", &self.voter.to_hex())
            .finish_non_exhaustive()
    }
}

/// `HMAC-SHA256(key, msg)` (RFC 2104) for a 32-byte key.
fn hmac(key: &[u8; 32], msg: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    block[..32].copy_from_slice(key);
    let pad = |b: u8| block.map(|k| k ^ b);
    let mut inner = Sha256::new();
    inner.update(pad(0x36));
    inner.update(msg);
    let inner = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(pad(0x5c));
    outer.update(inner);
    outer.finalize().into()
}

/// Strict verification of a signature over `c3-arena-v2\n || p` (weak keys refused), as the
/// hub verifies it (section 7).
pub fn verify(public_key: &[u8; 32], p: &[u8], sig: &[u8; 64]) -> bool {
    verify_signed(public_key, &signed_bytes(p), sig)
}

/// Strict verification over bytes that already carry the prefix (the form
/// [`c3_votes::check_request`] injects).
pub fn verify_signed(public_key: &[u8; 32], signed: &[u8], sig: &[u8; 64]) -> bool {
    let Ok(vk) = ed25519_dalek::VerifyingKey::from_bytes(public_key) else {
        return false;
    };
    let sig = ed25519_dalek::Signature::from_bytes(sig);
    !vk.is_weak() && vk.verify_strict(signed, &sig).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 4231 test case 2 has a short key; with a 32-byte key the construction is the same
    // padding. Checked against an independent computation: HMAC over the empty message.
    #[test]
    fn hmac_is_rfc_2104() {
        // RFC 4231 test case 1 uses a 20-byte key 0x0b..; pad it to the 32-byte form: an HMAC key
        // shorter than the block is zero-padded, so 0x0b*20 + 0x00*12 gives the same MAC.
        let mut key = [0u8; 32];
        key[..20].copy_from_slice(&[0x0b; 20]);
        let mac = hmac(&key, b"Hi There");
        assert_eq!(
            c3_votes::hex::encode(&mac),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }

    // K21: the seed is never in a `Debug`.
    #[test]
    fn debug_shows_no_seed_and_no_mac() {
        let seed: [u8; 32] = std::array::from_fn(|i| i as u8);
        let k = Key::from_seed(seed);
        let shown = format!("{k:?} {:#?}", k);
        assert!(shown.contains(&k.voter().to_hex()), "{shown}");
        for secret in [
            c3_votes::hex::encode(&seed),
            c3_votes::hex::encode(&k.mac()),
        ] {
            assert!(!shown.contains(&secret), "{shown}");
            assert!(!shown.contains(&secret[..16]), "{shown}");
        }
        assert!(!shown.contains("000102030405"), "{shown}");
    }
}

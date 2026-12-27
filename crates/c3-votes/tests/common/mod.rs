//! Shared test helpers: real Ed25519 signatures (dev-dependency only - the crate itself takes
//! verification injected).

#![allow(dead_code)]

use c3_votes::{encode_body, signed_bytes, Payload};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

/// The test seed of the vectors: `000102...1f`.
pub fn test_seed() -> [u8; 32] {
    let mut s = [0u8; 32];
    for (i, b) in s.iter_mut().enumerate() {
        *b = u8::try_from(i).unwrap();
    }
    s
}

pub fn public_key(seed: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(seed).verifying_key().to_bytes()
}

/// The body C3 sends for `p`, signed with `seed`.
pub fn signed_body(seed: &[u8; 32], p: &Payload) -> Vec<u8> {
    let sk = SigningKey::from_bytes(seed);
    let sig = sk.sign(&signed_bytes(&p.encode())).to_bytes();
    encode_body(&sk.verifying_key().to_bytes(), p, &sig)
}

/// Strict verification, weak keys refused - what the hub injects.
pub fn verify(key: &[u8; 32], msg: &[u8], sig: &[u8; 64]) -> bool {
    match VerifyingKey::from_bytes(key) {
        Ok(vk) => !vk.is_weak() && vk.verify_strict(msg, &Signature::from_bytes(sig)).is_ok(),
        Err(_) => false,
    }
}

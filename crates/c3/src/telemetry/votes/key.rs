//! The voter's key (`arena.key` in the telemetry home): the 32-byte seed of an Ed25519 key, as 64
//! lowercase hex digits, and on the second line the hub it votes at - one key, one hub (read back
//! also with a byte-order mark before it or with capital digits: an editor's spelling of the same key). Made at the
//! first request to the hub (a vote, or `c3 arena --confirm-github`), written
//! whole (a temporary file renamed into place; owner-only on Unix), never printed or logged: no
//! message and no `Debug` output carries a byte of it. The hub sees the public key and keeps only
//! the voter id it hashes to.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

/// The key file in the telemetry home.
pub const KEY_FILE: &str = "arena.key";
/// A key file that held no key, set aside by a deletion ([`super::forget_in`]): what its name begins
/// with.
pub const NO_KEY_FILES: &str = "arena.key.no-key-";
/// (R1) A key that was not the one the records were sent with, set aside by a deletion: nothing is
/// signed with it. What its name begins with.
pub const OTHER_KEY_FILES: &str = "arena.key.not-the-votes-";
/// What the signature covers before the payload (the contract's envelope).
pub const SIG_DOMAIN: &[u8] = b"c3-arena-v1\n";
/// What the voter id hashes before the public key.
pub const VOTER_DOMAIN: &[u8] = b"c3-arena-voter-v1\n";

/// The voter's signing key. Its `Debug` names nothing of it.
pub struct ArenaKey {
    signing: SigningKey,
    /// The address of the one hub it is used at.
    pub hub: String,
}

impl std::fmt::Debug for ArenaKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ArenaKey(..)")
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Exactly `2 * N` lowercase hex digits as bytes, else `None`.
fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let b = s.as_bytes();
    if b.len() != 2 * N {
        return None;
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = (digit(b[2 * i])? << 4) | digit(b[2 * i + 1])?;
    }
    Some(out)
}

impl ArenaKey {
    /// The key of a seed, for the hub at `hub`.
    pub fn from_seed(seed: &[u8; 32], hub: &str) -> ArenaKey {
        ArenaKey {
            signing: SigningKey::from_bytes(seed),
            hub: hub.to_string(),
        }
    }

    /// The public key, 64 lowercase hex digits (the envelope's `key`).
    pub fn public_hex(&self) -> String {
        hex(&self.signing.verifying_key().to_bytes())
    }

    /// The voter id the hub keeps: the first 32 hex digits of
    /// `SHA-256("c3-arena-voter-v1\n" || public key)`.
    pub fn voter(&self) -> String {
        let mut h = Sha256::new();
        h.update(VOTER_DOMAIN);
        h.update(self.signing.verifying_key().to_bytes());
        hex(&h.finalize()[..16])
    }

    /// The signature of a payload exactly as sent: over `c3-arena-v1\n` and its bytes.
    pub fn sign_hex(&self, payload: &str) -> String {
        let mut msg = Vec::with_capacity(SIG_DOMAIN.len() + payload.len());
        msg.extend_from_slice(SIG_DOMAIN);
        msg.extend_from_slice(payload.as_bytes());
        hex(&self.signing.sign(&msg).to_bytes())
    }

    /// The request body: `{"key": <public key>, "payload": <the payload as a string>, "sig": ...}`.
    pub fn envelope(&self, payload: &str) -> String {
        format!(
            "{{\"key\":\"{}\",\"payload\":{},\"sig\":\"{}\"}}",
            self.public_hex(),
            serde_json::Value::String(payload.to_string()),
            self.sign_hex(payload)
        )
    }
}

/// What the key file says (read, looked at and dropped: never stored).
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum KeyState {
    /// No key file: nothing was ever voted (or it was deleted).
    Missing,
    /// A key file that cannot be read now: why. It may read again.
    Unreadable(String),
    /// A key file that reads and holds no key: why (never its content). The key is lost.
    Damaged(String),
    Key(ArenaKey),
}

/// The key file under `dir`.
pub fn key_path(dir: &Path) -> PathBuf {
    dir.join(KEY_FILE)
}

/// Read the key under `dir` (nothing is made).
pub fn read_key(dir: &Path) -> KeyState {
    let path = key_path(dir);
    match fs::read_to_string(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => KeyState::Missing,
        Err(e) => KeyState::Unreadable(format!(
            "the arena key {} cannot be read ({})",
            path.display(),
            c3_core::one_line(&e.to_string())
        )),
        Ok(t) => {
            // as C3 wrote it, or as an editor saved it: the same key
            let mut lines = t.trim_start_matches('\u{feff}').lines().map(str::trim);
            let seed = lines
                .next()
                .and_then(|l| unhex::<32>(&l.to_ascii_lowercase()));
            let hub = lines.next().filter(|h| !h.is_empty());
            match (seed, hub) {
                (Some(seed), Some(hub)) => KeyState::Key(ArenaKey::from_seed(&seed, hub)),
                _ => KeyState::Damaged(format!(
                    "the arena key {} is no key (64 hex digits, then the address of its hub)",
                    path.display()
                )),
            }
        }
    }
}

/// Whether a key file is there (readable or not).
pub fn key_present(dir: &Path) -> bool {
    key_path(dir).exists()
}

/// `N` (at most 32) random bytes: SHA-256 over four v4 UUIDs (the system's random source, as the
/// salt is made) and the time, so the result has the full entropy of its length.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut h = Sha256::new();
    h.update(b"c3-arena-random-v1\n");
    for _ in 0..4 {
        h.update(uuid::Uuid::new_v4().as_bytes());
    }
    h.update(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
            .to_le_bytes(),
    );
    let d = h.finalize();
    let mut out = [0u8; N];
    out.copy_from_slice(&d[..N]);
    out
}

/// Eight random bytes as 16 lowercase hex digits (a nonce).
pub fn random_hex8() -> String {
    hex(&random_bytes::<8>())
}

/// Sixteen random bytes as 32 lowercase hex digits (the salt of the case ids).
pub fn random_hex16() -> String {
    hex(&random_bytes::<16>())
}

/// A random number (the due time of a revision).
pub fn random_u64() -> u64 {
    u64::from_le_bytes(random_bytes::<8>())
}

/// The key under `dir`, made for `hub` when there is none. The caller holds the vote state's lock, so
/// two processes never make two keys. A key file that cannot be read is never replaced.
pub fn key_or_make(dir: &Path, hub: &str) -> Result<ArenaKey, String> {
    match read_key(dir) {
        KeyState::Key(k) => Ok(k),
        KeyState::Unreadable(why) | KeyState::Damaged(why) => Err(why),
        KeyState::Missing => {
            let seed = random_bytes::<32>();
            write_owner_only(
                &key_path(dir),
                format!("{}\n{hub}\n", hex(&seed)).as_bytes(),
            )?;
            match read_key(dir) {
                KeyState::Key(k) => Ok(k),
                KeyState::Unreadable(why) | KeyState::Damaged(why) => Err(why),
                KeyState::Missing => Err(format!(
                    "the arena key {} could not be made",
                    key_path(dir).display()
                )),
            }
        }
    }
}

/// Write `bytes` to a temporary file beside `path` (owner-only on Unix) and rename it into place.
fn write_owner_only(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir).map_err(|e| {
        format!(
            "{} could not be made ({})",
            dir.display(),
            c3_core::one_line(&e.to_string())
        )
    })?;
    let tmp = dir.join(format!(".{KEY_FILE}.{}.tmp", uuid::Uuid::new_v4().simple()));
    let write = || -> std::io::Result<()> {
        let mut o = fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!(
            "the arena key {} could not be written ({})",
            path.display(),
            c3_core::one_line(&e.to_string())
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VECTORS: &str = include_str!("testdata/stage2-vectors.json");

    fn vectors() -> serde_json::Value {
        serde_json::from_str(VECTORS).unwrap()
    }

    fn test_key() -> ArenaKey {
        let seed = unhex::<32>(vectors()["seed"].as_str().unwrap()).unwrap();
        ArenaKey::from_seed(&seed, "https://xelth.com/T")
    }

    // The vectors, byte for byte: the public key, the voter id, every signature.
    #[test]
    fn the_vectors_sign_byte_for_byte() {
        let v = vectors();
        let k = test_key();
        assert_eq!(k.voter(), v["voter"].as_str().unwrap());
        for m in ["case", "withdrawal", "forget"] {
            assert_eq!(k.public_hex(), v[m]["key"].as_str().unwrap(), "{m}");
            assert_eq!(
                k.sign_hex(v[m]["payload"].as_str().unwrap()),
                v[m]["sig"].as_str().unwrap(),
                "{m}"
            );
        }
        // the envelope carries the payload as a string, exactly as signed
        let payload = v["case"]["payload"].as_str().unwrap();
        let env: serde_json::Value = serde_json::from_str(&k.envelope(payload)).unwrap();
        assert_eq!(env["payload"].as_str().unwrap(), payload);
        assert_eq!(env["sig"], v["case"]["sig"]);
        assert_eq!(env.as_object().unwrap().len(), 3);
    }

    // The key is made once, read back the same, never shown by Debug; a file that is no key is
    // never replaced.
    #[test]
    fn the_key_is_made_once_and_never_shown() {
        let dir = std::env::temp_dir().join(format!(
            "c3-arena-key-{}-{}",
            std::process::id(),
            random_hex8()
        ));
        let _ = fs::remove_dir_all(&dir);
        assert!(matches!(read_key(&dir), KeyState::Missing));
        let k = key_or_make(&dir, "https://xelth.com/T").unwrap();
        let again = key_or_make(&dir, "https://xelth.com/T").unwrap();
        assert_eq!(k.public_hex(), again.public_hex());
        assert_eq!(again.hub, "https://xelth.com/T");
        let text = fs::read_to_string(key_path(&dir)).unwrap();
        let seed = text.lines().next().unwrap();
        assert_eq!(seed.len(), 64);
        assert_eq!(text, format!("{seed}\nhttps://xelth.com/T\n"));
        let shown = format!("{k:?} {:?}", read_key(&dir));
        assert!(!shown.contains(&seed[..16]), "{shown}");
        // another spelling of the same key is the key
        fs::write(
            key_path(&dir),
            format!("\u{feff}{}\r\nhttps://xelth.com/T\r\n", seed.to_uppercase()),
        )
        .unwrap();
        assert!(
            matches!(read_key(&dir), KeyState::Key(r) if r.public_hex() == k.public_hex() && r.hub == k.hub)
        );
        // a key that names no hub is no key
        fs::write(key_path(&dir), format!("{seed}\n")).unwrap();
        assert!(matches!(read_key(&dir), KeyState::Damaged(_)));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(key_path(&dir)).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "{mode:o}");
        }
        fs::write(key_path(&dir), "not a key").unwrap();
        let why = key_or_make(&dir, "https://xelth.com/T").unwrap_err();
        assert!(
            why.contains("is no key") && !why.contains("not a key"),
            "{why}"
        );
        assert_eq!(fs::read_to_string(key_path(&dir)).unwrap(), "not a key");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn random_bytes_differ() {
        assert_ne!(random_bytes::<32>(), random_bytes::<32>());
        assert_eq!(random_hex8().len(), 16);
    }
}

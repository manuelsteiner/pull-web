//! Ids and tokens. Ids the hub sees are 15 characters `[a-z0-9]`, as
//! PocketBase makes them and as `core::queue::ShotId` and
//! `core::bag::cache_name` expect.

use rand::Rng;
use sha2::{Digest, Sha256};

const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

/// A fresh 15-character id.
pub fn new_id() -> String {
    let mut rng = rand::rng();
    (0..15).map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char).collect()
}

/// Whether `s` is a valid id (15 characters `[a-z0-9]`).
pub fn is_id(s: &str) -> bool {
    s.len() == 15 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// A fresh 40-character bearer token (hub, phone, agent). Shown once.
pub fn new_token() -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::rng();
    (0..40).map(|_| T[rng.random_range(0..T.len())] as char).collect()
}

/// SHA-256 hex of a token: the only form that is stored.
pub fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_have_the_hub_format() {
        for _ in 0..100 {
            let id = new_id();
            assert!(is_id(&id), "{id}");
            // The hub's own parser accepts it.
            assert!(pull_core::queue::ShotId::parse(&id).is_some());
        }
        assert!(!is_id("TOO-SHORT"));
        assert!(!is_id("abcdefghij1234Z"));
    }

    #[test]
    fn token_hash_is_sha256_hex() {
        assert_eq!(token_hash("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(new_token().len(), 40);
    }
}

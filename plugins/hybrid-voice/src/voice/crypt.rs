//! The datagram encryption of the voice chat: AES-128-GCM with the player's 16-byte secret as
//! the key, a 12-byte nonce in front of the ciphertext and the 16-byte tag behind it.

use super::codec::write_varint;
use ring::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};

use super::wire::{IV_LEN, MAGIC, TAG_LEN};

/// A player's key.
pub(crate) struct Key(LessSafeKey);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key")
    }
}

impl Key {
    pub(crate) fn new(secret: &[u8; 16]) -> Option<Key> {
        Some(Key(LessSafeKey::new(
            UnboundKey::new(&AES_128_GCM, secret).ok()?,
        )))
    }

    /// Decrypts `payload` (nonce, ciphertext, tag) in place: the plaintext.
    pub(crate) fn open<'a>(&self, payload: &'a mut [u8]) -> Option<&'a [u8]> {
        let (iv, sealed) = payload.split_at_mut_checked(IV_LEN)?;
        let nonce = Nonce::try_assume_unique_for_key(iv).ok()?;
        let plain = self.0.open_in_place(nonce, Aad::empty(), sealed).ok()?;
        Some(plain)
    }

    /// Writes the clientbound datagram of `plain` to `out`: the magic byte and the encrypted
    /// payload with its length. `nonce` must never repeat for this key.
    pub(crate) fn seal(&self, plain: &[u8], nonce: [u8; IV_LEN], out: &mut Vec<u8>) -> bool {
        out.clear();
        out.push(MAGIC);
        let len = plain
            .len()
            .checked_add(IV_LEN + TAG_LEN)
            .and_then(|n| i32::try_from(n).ok());
        let Some(len) = len else {
            return false;
        };
        write_varint(out, len);
        out.extend_from_slice(&nonce);
        let start = out.len();
        out.extend_from_slice(plain);
        let Some(body) = out.get_mut(start..) else {
            return false;
        };
        let Ok(tag) = self.0.seal_in_place_separate_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::empty(),
            body,
        ) else {
            return false;
        };
        out.extend_from_slice(tag.as_ref());
        true
    }
}

/// Nonces for [`Key::seal`]: a random prefix of this server run and a counter, unique for every
/// key of the run.
#[derive(Debug)]
pub(crate) struct Nonces {
    prefix: [u8; 4],
    counter: u64,
}

impl Nonces {
    pub(crate) fn new() -> Nonces {
        Nonces {
            prefix: super::rand_bytes().unwrap_or_default(),
            counter: 0,
        }
    }

    pub(crate) fn next(&mut self) -> [u8; IV_LEN] {
        self.counter = self.counter.wrapping_add(1);
        let mut n = [0u8; IV_LEN];
        let (head, tail) = n.split_at_mut(4);
        head.copy_from_slice(&self.prefix);
        tail.copy_from_slice(&self.counter.to_be_bytes());
        n
    }
}

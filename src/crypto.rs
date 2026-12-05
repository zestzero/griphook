//! Authenticated profile snapshot codec (opaque bytes in, opaque bytes out).

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{AeadInPlace, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

pub const MAGIC: &[u8; 8] = b"GRIPHOOK";
pub const FORMAT_VERSION: u16 = 1;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 24;
pub const TAG_LEN: usize = 16;
pub const KEY_LEN: usize = 32;
pub const HEADER_LEN: usize = 8 + 2 + SALT_LEN + NONCE_LEN; // 50
pub const MAX_PLAINTEXT: usize = 8 * 1024 * 1024;
pub const MAX_FILE: usize = HEADER_LEN + MAX_PLAINTEXT + TAG_LEN;
pub const MIN_PASSPHRASE: usize = 15;
pub const MAX_PASSPHRASE: usize = 1024;

const ARGON2_M_KIB: u32 = 65_536;
const ARGON2_T: u32 = 3;
const ARGON2_P: u32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CryptoError {
    InvalidVault,
    UnsupportedVersion,
    UnlockFailed,
    PassphrasePolicy,
    Entropy,
    TooLarge,
}

impl std::fmt::Display for CryptoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidVault => "Vault file is invalid",
            Self::UnsupportedVersion => "Unsupported vault format",
            Self::UnlockFailed => {
                "Could not unlock: incorrect passphrase or damaged vault"
            }
            Self::PassphrasePolicy => "Passphrase does not meet requirements",
            Self::Entropy => "Could not obtain secure randomness",
            Self::TooLarge => "Vault is too large to save",
        })
    }
}

impl std::error::Error for CryptoError {}

#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Key(pub [u8; KEY_LEN]);

impl Key {
    pub fn ct_eq(&self, other: &Self) -> bool {
        bool::from(self.0.ct_eq(&other.0))
    }
}

#[derive(Clone)]
pub struct Salt(pub [u8; SALT_LEN]);

fn argon2() -> Result<Argon2<'static>, CryptoError> {
    let params = Params::new(ARGON2_M_KIB, ARGON2_T, ARGON2_P, Some(KEY_LEN))
        .map_err(|_| CryptoError::InvalidVault)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

pub fn validate_new_passphrase(passphrase: &[u8]) -> Result<(), CryptoError> {
    if passphrase.len() < MIN_PASSPHRASE || passphrase.len() > MAX_PASSPHRASE {
        return Err(CryptoError::PassphrasePolicy);
    }
    if !passphrase.is_empty() && std::str::from_utf8(passphrase).is_err() {
        return Err(CryptoError::PassphrasePolicy);
    }
    Ok(())
}

pub fn random_bytes<const N: usize>() -> Result<[u8; N], CryptoError> {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).map_err(|_| CryptoError::Entropy)?;
    Ok(buf)
}

pub fn derive_key(passphrase: &[u8], salt: &Salt) -> Result<Key, CryptoError> {
    let mut key = Key([0u8; KEY_LEN]);
    argon2()?
        .hash_password_into(passphrase, &salt.0, &mut key.0)
        .map_err(|_| CryptoError::UnlockFailed)?;
    Ok(key)
}

pub fn seal(plaintext: &[u8], key: &Key, salt: &Salt) -> Result<Vec<u8>, CryptoError> {
    if plaintext.len() > MAX_PLAINTEXT {
        return Err(CryptoError::TooLarge);
    }
    let nonce_bytes = random_bytes::<NONCE_LEN>()?;
    let mut out = Vec::with_capacity(HEADER_LEN + plaintext.len() + TAG_LEN);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&salt.0);
    out.extend_from_slice(&nonce_bytes);

    let mut body = Zeroizing::new(plaintext.to_vec());
    let cipher = XChaCha20Poly1305::new_from_slice(&key.0).map_err(|_| CryptoError::InvalidVault)?;
    let nonce = XNonce::from_slice(&nonce_bytes);
    let aad = &out[..HEADER_LEN];
    let tag = cipher
        .encrypt_in_place_detached(nonce, aad, body.as_mut_slice())
        .map_err(|_| CryptoError::InvalidVault)?;
    out.extend_from_slice(&body);
    out.extend_from_slice(&tag);
    Ok(out)
}

pub fn inspect_header(file: &[u8]) -> Result<(Salt, [u8; NONCE_LEN]), CryptoError> {
    if file.len() < HEADER_LEN + TAG_LEN {
        return Err(CryptoError::InvalidVault);
    }
    if file.len() > MAX_FILE {
        return Err(CryptoError::InvalidVault);
    }
    if &file[..8] != MAGIC {
        return Err(CryptoError::InvalidVault);
    }
    let version = u16::from_le_bytes([file[8], file[9]]);
    if version != FORMAT_VERSION {
        return Err(CryptoError::UnsupportedVersion);
    }
    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&file[10..10 + SALT_LEN]);
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&file[10 + SALT_LEN..HEADER_LEN]);
    Ok((Salt(salt), nonce))
}

/// Authenticate and decrypt. Caller must validate/parse plaintext afterwards.
pub fn open(file: &[u8], passphrase: &[u8]) -> Result<(Key, Salt, Zeroizing<Vec<u8>>), CryptoError> {
    let (salt, _nonce) = inspect_header(file)?;
    let key = derive_key(passphrase, &salt)?;
    let plain = open_with_key(file, &key)?;
    Ok((key, salt, plain))
}

pub fn open_with_key(file: &[u8], key: &Key) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let (_salt, nonce_bytes) = inspect_header(file)?;
    let ct_end = file.len() - TAG_LEN;
    if ct_end < HEADER_LEN {
        return Err(CryptoError::InvalidVault);
    }
    let aad = &file[..HEADER_LEN];
    let mut body = Zeroizing::new(file[HEADER_LEN..ct_end].to_vec());
    let mut tag = [0u8; TAG_LEN];
    tag.copy_from_slice(&file[ct_end..]);
    let cipher = XChaCha20Poly1305::new_from_slice(&key.0).map_err(|_| CryptoError::InvalidVault)?;
    let nonce = XNonce::from_slice(&nonce_bytes);
    cipher
        .decrypt_in_place_detached(nonce, aad, body.as_mut_slice(), &tag.into())
        .map_err(|_| CryptoError::UnlockFailed)?;
    if body.len() > MAX_PLAINTEXT {
        return Err(CryptoError::InvalidVault);
    }
    Ok(body)
}

#[cfg(test)]
mod vault_crypto_tests {
    use super::*;

    fn phrase() -> &'static [u8] {
        b"synthetic-test-pass"
    }

    #[test]
    fn vault_roundtrip_and_aad() {
        let salt = Salt(random_bytes().unwrap());
        let key = derive_key(phrase(), &salt).unwrap();
        let pt = b"{\"vaults\":[]}";
        let file = seal(pt, &key, &salt).unwrap();
        let (k2, s2, out) = open(&file, phrase()).unwrap();
        assert!(key.ct_eq(&k2));
        assert_eq!(salt.0, s2.0);
        assert_eq!(&out[..], pt);

        let mut bad = file.clone();
        bad[HEADER_LEN / 2] ^= 0x01;
        assert!(matches!(open(&bad, phrase()), Err(CryptoError::UnlockFailed)));

        let mut bad2 = file.clone();
        let last = bad2.len() - 1;
        bad2[last] ^= 0x01;
        assert!(matches!(open(&bad2, phrase()), Err(CryptoError::UnlockFailed)));
    }

    #[test]
    fn vault_wrong_passphrase_and_truncation() {
        let salt = Salt(random_bytes().unwrap());
        let key = derive_key(phrase(), &salt).unwrap();
        let file = seal(b"{}", &key, &salt).unwrap();
        assert!(matches!(open(&file, b"synthetic-test-passX"), Err(CryptoError::UnlockFailed)));
        assert!(matches!(open(&file[..HEADER_LEN + 4], phrase()), Err(CryptoError::InvalidVault)));
        let mut ver = file.clone();
        ver[8] = 9;
        assert!(matches!(open(&ver, phrase()), Err(CryptoError::UnsupportedVersion)));
    }

    #[test]
    fn vault_fresh_nonce_each_seal() {
        let salt = Salt(random_bytes().unwrap());
        let key = derive_key(phrase(), &salt).unwrap();
        let a = seal(b"one", &key, &salt).unwrap();
        let b = seal(b"one", &key, &salt).unwrap();
        assert_ne!(&a[10 + SALT_LEN..HEADER_LEN], &b[10 + SALT_LEN..HEADER_LEN]);
        assert!(!a.windows(3).any(|w| w == b"one"));
    }
}

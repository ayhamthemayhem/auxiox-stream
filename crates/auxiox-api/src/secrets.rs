//! CFG-002: secrets (tokens, API keys) set in the admin UI are stored in the database,
//! encrypted with XChaCha20-Poly1305 under a key kept in `data_dir/secret.key` (mode 0600).
//! The secret's name is the associated data, so a ciphertext cannot be moved to another name.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

use auxiox_db::Db;

/// The secrets the admin UI may set, with the config key each one stands in for.
pub const NAMES: &[(&str, &str)] = &[
    ("discogs_token", "metadata.discogs_token"),
    ("acoustid_api_key", "metadata.acoustid_api_key"),
    ("acoustid_user_key", "metadata.acoustid_user_key"),
    ("lastfm_api_key", "metadata.lastfm_api_key"),
];

pub fn is_known(name: &str) -> bool {
    NAMES.iter().any(|(n, _)| *n == name)
}

#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("secret key file {0}: {1}")]
    KeyFile(String, std::io::Error),
    #[error("secret key file {0} is not 32 bytes")]
    BadKey(String),
    #[error("cannot decrypt secret {0} (was secret.key replaced?)")]
    Decrypt(String),
    #[error(transparent)]
    Db(#[from] auxiox_db::DbError),
}

pub struct SecretBox {
    cipher: XChaCha20Poly1305,
}

impl SecretBox {
    /// Loads the key from `path`, creating it (mode 0600) on first use.
    pub fn load_or_create(path: &Path) -> Result<Self, SecretError> {
        let shown = path.display().to_string();
        let key = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut key = vec![0u8; 32];
                rand::fill(&mut key[..]);
                write_private(path, &key).map_err(|e| SecretError::KeyFile(shown.clone(), e))?;
                key
            }
            Err(e) => return Err(SecretError::KeyFile(shown, e)),
        };
        let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| SecretError::BadKey(shown))?;
        Ok(SecretBox { cipher })
    }

    #[cfg(test)]
    pub fn with_key(key: [u8; 32]) -> Self {
        SecretBox { cipher: XChaCha20Poly1305::new_from_slice(&key).expect("32-byte key") }
    }

    pub fn seal(&self, name: &str, value: &str) -> (Vec<u8>, Vec<u8>) {
        let mut nonce = [0u8; 24];
        rand::fill(&mut nonce[..]);
        let ct = self
            .cipher
            .encrypt(&XNonce::from(nonce), Payload { msg: value.as_bytes(), aad: name.as_bytes() })
            .expect("encryption with a valid key cannot fail");
        (nonce.to_vec(), ct)
    }

    pub fn open(&self, name: &str, nonce: &[u8], ciphertext: &[u8]) -> Result<String, SecretError> {
        let nonce: [u8; 24] = nonce.try_into().map_err(|_| SecretError::Decrypt(name.into()))?;
        let plain = self
            .cipher
            .decrypt(&XNonce::from(nonce), Payload { msg: ciphertext, aad: name.as_bytes() })
            .map_err(|_| SecretError::Decrypt(name.into()))?;
        String::from_utf8(plain).map_err(|_| SecretError::Decrypt(name.into()))
    }

    pub async fn store(&self, db: &Db, name: &str, value: &str, now: i64) -> Result<(), SecretError> {
        let (nonce, ct) = self.seal(name, value);
        auxiox_db::secrets::set(db, name, &nonce, &ct, now).await?;
        Ok(())
    }

    /// Every stored secret, decrypted. One that cannot be decrypted is skipped with a warning.
    pub async fn load_all(&self, db: &Db) -> Result<BTreeMap<String, (String, i64)>, SecretError> {
        let mut out = BTreeMap::new();
        for row in auxiox_db::secrets::all(db).await? {
            match self.open(&row.name, &row.nonce, &row.ciphertext) {
                Ok(v) => {
                    out.insert(row.name, (v, row.updated_at));
                }
                Err(e) => tracing::warn!(error = %e, "ignoring a stored secret"),
            }
        }
        Ok(out)
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_and_open_roundtrip_bound_to_the_name() {
        let b = SecretBox::with_key([7; 32]);
        let (nonce, ct) = b.seal("discogs_token", "abc123");
        assert!(!ct.windows(6).any(|w| w == b"abc123"));
        assert_eq!(b.open("discogs_token", &nonce, &ct).unwrap(), "abc123");
        assert!(b.open("lastfm_api_key", &nonce, &ct).is_err());
        assert!(SecretBox::with_key([8; 32]).open("discogs_token", &nonce, &ct).is_err());
    }

    #[test]
    fn key_file_is_created_private_and_reused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("secret.key");
        let a = SecretBox::load_or_create(&path).unwrap();
        let (nonce, ct) = a.seal("x", "v");
        let b = SecretBox::load_or_create(&path).unwrap();
        assert_eq!(b.open("x", &nonce, &ct).unwrap(), "v");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
}

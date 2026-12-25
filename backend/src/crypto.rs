use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use thiserror::Error;

const NONCE_LEN: usize = 12;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("encryption failed")]
    EncryptFailed,
    #[error("decryption failed")]
    DecryptFailed,
}

#[derive(Clone)]
pub struct TokenCipher {
    key_bytes: [u8; 32],
}

impl TokenCipher {
    /// Builds a 256-bit AES-GCM key from either a 64-char hex string (exact 32 bytes)
    /// or an arbitrary high-entropy secret string derived with domain-separated SHA-256.
    pub fn from_secret(secret: &str) -> Self {
        let key_bytes = if secret.len() == 64 {
            if let Ok(decoded) = hex::decode(secret) {
                if decoded.len() == 32 {
                    let mut arr = [0u8; 32];
                    arr.copy_from_slice(&decoded);
                    return Self { key_bytes: arr };
                }
            }
            derive_key(secret)
        } else {
            derive_key(secret)
        };
        Self { key_bytes }
    }

    pub fn encrypt(&self, plaintext: &str) -> Result<String, CryptoError> {
        let key = Key::<Aes256Gcm>::from_slice(&self.key_bytes);
        let cipher = Aes256Gcm::new(key);

        let mut nonce_bytes = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        let ciphertext = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|_| CryptoError::EncryptFailed)?;

        let mut combined = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ciphertext);
        Ok(URL_SAFE_NO_PAD.encode(combined))
    }

    pub fn decrypt(&self, encoded: &str) -> Result<String, CryptoError> {
        let combined = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| CryptoError::DecryptFailed)?;
        if combined.len() <= NONCE_LEN {
            return Err(CryptoError::DecryptFailed);
        }

        let (nonce_bytes, ciphertext) = combined.split_at(NONCE_LEN);
        let key = Key::<Aes256Gcm>::from_slice(&self.key_bytes);
        let cipher = Aes256Gcm::new(key);
        let nonce = Nonce::from_slice(nonce_bytes);

        let plaintext = cipher
            .decrypt(nonce, ciphertext)
            .map_err(|_| CryptoError::DecryptFailed)?;
        String::from_utf8(plaintext).map_err(|_| CryptoError::DecryptFailed)
    }
}

fn derive_key(secret: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"exilense-poe2-token-cipher-v1:");
    hasher.update(secret.as_bytes());
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// Generates a URL-safe cryptographically random token (`bytes` raw entropy).
pub fn random_urlsafe_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

/// Generates an OAuth 2.1 PKCE `(code_verifier, code_challenge)` pair using `S256`.
pub fn generate_pkce_s256() -> (String, String) {
    // 32 random bytes -> 43 base64url chars (within RFC 7636 43..=128 range)
    let verifier = random_urlsafe_token(32);
    let challenge = pkce_challenge_s256(&verifier);
    (verifier, challenge)
}

pub fn pkce_challenge_s256(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

/// Stable short hash for namespacing cache and rate-limit keys without exposing PII/tokens.
pub fn short_sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    hex::encode(&digest[..16])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_aes_gcm_encryption() {
        let cipher = TokenCipher::from_secret(&"ab".repeat(32));
        let token = "486132c90fedb152360bc0e1aa54eea155768eb9";
        let enc1 = cipher.encrypt(token).expect("encrypt");
        let enc2 = cipher.encrypt(token).expect("encrypt");
        assert_ne!(
            enc1, enc2,
            "fresh random nonce should produce distinct ciphertexts"
        );
        assert_eq!(cipher.decrypt(&enc1).expect("decrypt"), token);
        assert_eq!(cipher.decrypt(&enc2).expect("decrypt"), token);

        let wrong_cipher = TokenCipher::from_secret(&"cd".repeat(32));
        assert!(wrong_cipher.decrypt(&enc1).is_err());
    }

    #[test]
    fn pkce_s256_matches_rfc7636_vector() {
        // RFC 7636 Appendix B test vector
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(pkce_challenge_s256(verifier), expected);
    }
}

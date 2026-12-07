use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

const VERSION: u8 = 1;
const CONTEXT: &[u8] = b"lapis.plugin-oauth.tokens.v1\0";

/// Derive the token-sealing key from the operator master key, so OAuth
/// ciphertext never shares a key with other installation custody.
pub fn derive_key(master: &[u8; 32]) -> Zeroizing<[u8; 32]> {
    let mut hasher = Sha256::new();
    hasher.update(b"lapis.plugin-oauth.key.v1\0");
    hasher.update(master);
    let mut key = Zeroizing::new([0u8; 32]);
    key.copy_from_slice(&hasher.finalize());
    key
}

#[derive(Serialize, Deserialize)]
pub(super) struct Tokens {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
}

impl Drop for Tokens {
    fn drop(&mut self) {
        self.access_token.zeroize();
        self.refresh_token.zeroize();
    }
}

/// AES-256-GCM over the token pair. The associated data binds each ciphertext
/// to its vault, plugin and connection, so rows cannot be swapped.
pub struct Sealer(LessSafeKey);

impl Sealer {
    pub fn new(key: &[u8; 32]) -> Self {
        Self(LessSafeKey::new(
            UnboundKey::new(&AES_256_GCM, key).expect("AES-256 keys are 32 bytes"),
        ))
    }

    fn aad(vault: Uuid, plugin: &str, connection: Uuid) -> Vec<u8> {
        let mut aad = CONTEXT.to_vec();
        aad.extend_from_slice(vault.as_bytes());
        aad.extend_from_slice(plugin.as_bytes());
        aad.push(0);
        aad.extend_from_slice(connection.as_bytes());
        aad
    }

    pub(super) fn seal(
        &self,
        vault: Uuid,
        plugin: &str,
        connection: Uuid,
        tokens: &Tokens,
    ) -> Option<Vec<u8>> {
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).ok()?;
        let mut data = Zeroizing::new(serde_json::to_vec(tokens).ok()?);
        let mut sealed = data.to_vec();
        data.zeroize();
        self.0
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(Self::aad(vault, plugin, connection)),
                &mut sealed,
            )
            .ok()?;
        let mut result = Vec::with_capacity(sealed.len() + 13);
        result.push(VERSION);
        result.extend_from_slice(&nonce);
        result.extend_from_slice(&sealed);
        Some(result)
    }

    pub(super) fn open(
        &self,
        vault: Uuid,
        plugin: &str,
        connection: Uuid,
        sealed: &[u8],
    ) -> Option<Tokens> {
        if sealed.len() < 29 || sealed[0] != VERSION {
            return None;
        }
        let nonce = Nonce::try_assume_unique_for_key(&sealed[1..13]).ok()?;
        let mut data = Zeroizing::new(sealed[13..].to_vec());
        let plain = self
            .0
            .open_in_place(
                nonce,
                Aad::from(Self::aad(vault, plugin, connection)),
                &mut data,
            )
            .ok()?;
        serde_json::from_slice(plain).ok()
    }
}

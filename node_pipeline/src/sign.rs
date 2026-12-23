use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use base64::Engine as _;
use ed25519_dalek::{Signer as _, SigningKey};
use sha2::{Digest, Sha256};

use vpn_core::{signing_key_id_hex, SIGNING_PUBLIC_KEY_HEX};

pub struct Signer {
    key: SigningKey,
    key_id: String,
    public_hex: String,
}

impl Signer {
    pub fn load(explicit: Option<&Path>) -> Result<Self> {
        if let Ok(raw) = std::env::var("NODE_SIGNING_KEY_HEX") {
            if !raw.trim().is_empty() {
                return Self::from_seed_hex(&raw);
            }
        }
        let candidates: Vec<PathBuf> = explicit
            .map(Path::to_path_buf)
            .into_iter()
            .chain([
                PathBuf::from("keys/manifest_signing_key.hex"),
                PathBuf::from("../keys/manifest_signing_key.hex"),
            ])
            .collect();
        for path in candidates {
            if path.exists() {
                let raw = std::fs::read_to_string(&path)
                    .with_context(|| format!("reading signing key {}", path.display()))?;
                return Self::from_seed_hex(&raw);
            }
        }
        bail!(
            "no manifest signing key found. Set NODE_SIGNING_KEY_HEX (CI secret) or --signing-key <path>.\nThe key must match the public key embedded in /rust_core."
        )
    }

    pub fn from_seed_hex(raw: &str) -> Result<Self> {
        Self::from_seed_hex_with_public(raw, SIGNING_PUBLIC_KEY_HEX)
    }

    pub fn from_seed_hex_with_public(raw: &str, expected_public_hex: &str) -> Result<Self> {
        let bytes = hex::decode(raw.trim()).context("signing key is not valid hex")?;
        let seed: [u8; 32] = bytes
            .try_into()
            .map_err(|_| anyhow::anyhow!("signing key must be a 32-byte Ed25519 seed"))?;
        let key = SigningKey::from_bytes(&seed);
        let public_hex = hex::encode(key.verifying_key().to_bytes());
        if !public_hex.eq_ignore_ascii_case(expected_public_hex.trim()) {
            bail!(
                "signing key does not match the embedded public key.\nexpected {expected_public_hex}\nactual   {public_hex}\nRefusing to sign a manifest the app cannot verify."
            );
        }
        let key_id = signing_key_id_hex(&key.verifying_key().to_bytes());
        Ok(Self {
            key,
            key_id,
            public_hex,
        })
    }

    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    pub fn public_hex(&self) -> &str {
        &self.public_hex
    }

    pub fn sign(&self, bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(self.key.sign(bytes).to_bytes())
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: &str = "0707070707070707070707070707070707070707070707070707070707070707";

    fn signer() -> Signer {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let public = hex::encode(key.verifying_key().to_bytes());
        Signer::from_seed_hex_with_public(SEED, &public).unwrap()
    }

    #[test]
    fn ed25519_sign_verify_round_trip_matches_rust_core_schema() {
        let signer = signer();
        let payload = br#"{"schema_version":1,"hello":"world"}"#;
        let signature = signer.sign(payload);
        let key = ed25519_dalek::VerifyingKey::from_bytes(&signer.key.verifying_key().to_bytes())
            .unwrap();
        let decoded = ed25519_dalek::Signature::from_slice(
            &base64::engine::general_purpose::STANDARD
                .decode(&signature)
                .unwrap(),
        )
        .unwrap();
        key.verify_strict(payload, &decoded).unwrap();
        assert_eq!(signer.key_id().len(), 16);
    }

    #[test]
    fn mismatched_signing_key_is_refused() {
        let other = hex::encode(
            SigningKey::from_bytes(&[9u8; 32])
                .verifying_key()
                .to_bytes(),
        );
        let error = match Signer::from_seed_hex_with_public(SEED, &other) {
            Ok(_) => panic!("mismatched key must be refused"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("does not match"));
    }

    #[test]
    fn malformed_keys_are_rejected() {
        assert!(Signer::from_seed_hex_with_public("zz", SIGNING_PUBLIC_KEY_HEX).is_err());
        assert!(Signer::from_seed_hex_with_public("00", SIGNING_PUBLIC_KEY_HEX).is_err());
    }
}

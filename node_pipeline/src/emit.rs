use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use flate2::write::GzEncoder;
use flate2::Compression;
use vpn_core::Manifest;

use crate::sign::{sha256_hex, Signer};

pub struct EmitResult {
    pub manifest_path: PathBuf,
    pub gzip_path: PathBuf,
    pub signature_path: PathBuf,
    pub manifest_bytes: usize,
    pub gzip_bytes: usize,
    pub sha256: String,
}

pub fn emit(out_dir: &Path, manifest: &Manifest, signer: &Signer) -> Result<EmitResult> {
    manifest
        .validate(Some(signer.key_id()))
        .context("refusing to sign an invalid manifest")?;
    let insecure_nodes_count = manifest
        .locations
        .iter()
        .flat_map(|location| location.nodes.iter())
        .filter(|node| node.config.insecure == Some(true))
        .count();
    if insecure_nodes_count > 0 {
        anyhow::bail!(
            "refusing to sign a manifest carrying {insecure_nodes_count} insecure TLS nodes"
        );
    }
    std::fs::create_dir_all(out_dir)
        .with_context(|| format!("creating output directory {}", out_dir.display()))?;

    let manifest_bytes = serde_json::to_vec(manifest)?;
    let signature = signer.sign(&manifest_bytes);

    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&manifest_bytes)?;
    let gzip_bytes = encoder.finish()?;

    let manifest_path = out_dir.join("manifest.json");
    let gzip_path = out_dir.join("manifest.json.gz");
    let signature_path = out_dir.join("manifest.sig");

    std::fs::write(&manifest_path, &manifest_bytes)
        .with_context(|| format!("writing {}", manifest_path.display()))?;
    std::fs::write(&gzip_path, &gzip_bytes)
        .with_context(|| format!("writing {}", gzip_path.display()))?;
    std::fs::write(&signature_path, &signature)
        .with_context(|| format!("writing {}", signature_path.display()))?;

    let written_manifest = std::fs::read(&manifest_path)?;
    let written_signature = std::fs::read_to_string(&signature_path)?;
    let verified = vpn_core::verify_signed_manifest_with_key(
        &written_manifest,
        &written_signature,
        signer.public_hex(),
    )
    .context("emitted manifest failed its own signature self-check")?;
    if verified.key_id != signer.key_id() {
        anyhow::bail!("emitted manifest key id does not match the signer");
    }

    Ok(EmitResult {
        manifest_path,
        gzip_path,
        signature_path,
        manifest_bytes: manifest_bytes.len(),
        gzip_bytes: gzip_bytes.len(),
        sha256: sha256_hex(&manifest_bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use vpn_core::MANIFEST_SCHEMA_VERSION;

    fn test_signer() -> Signer {
        let seed = [7u8; 32];
        let key = ed25519_dalek::SigningKey::from_bytes(&seed);
        let public = hex::encode(key.verifying_key().to_bytes());
        Signer::from_seed_hex_with_public(&hex::encode(seed), &public).unwrap()
    }

    #[test]
    fn emitted_signature_verifies_and_gzip_matches_json() {
        let signer = test_signer();
        let manifest = Manifest {
            schema_version: MANIFEST_SCHEMA_VERSION,
            generated_at: 1_900_000_000,
            expires_at: 1_900_021_600,
            key_id: signer.key_id().to_string(),
            total_locations: 0,
            total_nodes: 0,
            locations: Vec::new(),
        };
        let dir = tempfile::tempdir().unwrap();
        let emitted = emit(dir.path(), &manifest, &signer).unwrap();
        assert!(emitted.manifest_path.exists());
        assert!(emitted.gzip_path.exists());
        assert!(emitted.signature_path.exists());
        assert!(emitted.gzip_bytes < emitted.manifest_bytes);

        let json = std::fs::read(&emitted.manifest_path).unwrap();
        let signature = std::fs::read_to_string(&emitted.signature_path).unwrap();
        let verified =
            vpn_core::verify_signed_manifest_with_key(&json, &signature, signer.public_hex())
                .unwrap();
        assert_eq!(verified.total_nodes, 0);

        let compressed = std::fs::read(&emitted.gzip_path).unwrap();
        let mut decoder = flate2::read::GzDecoder::new(compressed.as_slice());
        let mut decompressed = Vec::new();
        std::io::Read::read_to_end(&mut decoder, &mut decompressed).unwrap();
        assert_eq!(decompressed, json);

        let signature_raw = base64::engine::general_purpose::STANDARD
            .decode(signature.trim())
            .unwrap();
        assert_eq!(signature_raw.len(), 64);
    }
}

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use base64::Engine as _;
use clap::{Parser, Subcommand};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use vpn_core::integrity_registry as registry;

const INTEGRITY_FILES: [&str; 5] = [
    "vesper.exe",
    "vpn_core.dll",
    "sing-box.exe",
    "wintun.dll",
    "data/app.so",
];

const OPTIONAL_FILES: [&str; 1] = ["vesper-helper.exe"];

#[derive(Parser)]
#[command(
    name = "vesper-sign-release",
    about = "Vesper release manifest and binary seal signer"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Keygen {
        #[arg(long, default_value = "keys")]
        out_dir: PathBuf,
    },
    Sign {
        manifest: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        key: Option<PathBuf>,
    },
    Integrity {
        dir: PathBuf,
        #[arg(long)]
        key: Option<PathBuf>,
    },
    Verify {
        manifest: PathBuf,
        signature: PathBuf,
    },
    PublicKey,
    SocialsSeal,
}

fn load_signer(explicit: Option<&Path>) -> Result<SigningKey> {
    if let Ok(raw) = std::env::var("VESPER_VERSION_SIGNING_KEY_HEX") {
        if !raw.trim().is_empty() {
            return signer_from_hex(&raw);
        }
    }
    let candidates: Vec<PathBuf> = explicit
        .map(Path::to_path_buf)
        .into_iter()
        .chain([
            PathBuf::from("keys/version_signing_key.hex"),
            PathBuf::from("../keys/version_signing_key.hex"),
        ])
        .collect();
    for path in candidates {
        if path.exists() {
            let raw = std::fs::read_to_string(&path)
                .with_context(|| format!("reading signing key {}", path.display()))?;
            return signer_from_hex(&raw);
        }
    }
    bail!("no Vesper version signing key found; pass --key or set VESPER_VERSION_SIGNING_KEY_HEX");
}

fn signer_from_hex(raw: &str) -> Result<SigningKey> {
    let bytes = hex::decode(raw.trim()).context("version signing key is not valid hex")?;
    let seed: [u8; 32] = bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("version signing key must be a 32-byte Ed25519 seed"))?;
    let key = SigningKey::from_bytes(&seed);
    let public = hex::encode(key.verifying_key().to_bytes());
    if !public.eq_ignore_ascii_case(registry::version_public_key_hex().trim()) {
        bail!(
            "signing key does not match the embedded Vesper version public key.\nexpected {}\nactual   {}\nRefusing to sign a manifest the app cannot verify.",
            registry::version_public_key_hex(),
            public
        );
    }
    Ok(key)
}

fn sign_bytes(key: &SigningKey, bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(key.sign(bytes).to_bytes())
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn file_sha256(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(sha256_hex(&bytes))
}

fn keygen(out_dir: &Path) -> Result<()> {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|error| anyhow::anyhow!("entropy unavailable: {error}"))?;
    let key = SigningKey::from_bytes(&seed);
    std::fs::create_dir_all(out_dir)?;
    let secret_path = out_dir.join("version_signing_key.hex");
    let public_path = out_dir.join("version_public_key.hex");
    if secret_path.exists() {
        bail!(
            "{} already exists; refusing to overwrite a release key",
            secret_path.display()
        );
    }
    std::fs::write(&secret_path, format!("{}\n", hex::encode(seed)))?;
    std::fs::write(
        &public_path,
        format!("{}\n", hex::encode(key.verifying_key().to_bytes())),
    )?;
    println!("wrote {}", secret_path.display());
    println!("wrote {}", public_path.display());
    println!(
        "embed this public key into rust_core/src/integrity_registry.rs: {}",
        hex::encode(key.verifying_key().to_bytes())
    );
    Ok(())
}

fn sign_manifest(manifest: &Path, out: Option<&Path>, key: &SigningKey) -> Result<()> {
    let bytes =
        std::fs::read(manifest).with_context(|| format!("reading {}", manifest.display()))?;
    if bytes.is_empty() || bytes.len() > 131_072 {
        bail!("manifest size is outside the accepted range");
    }
    serde_json::from_slice::<serde_json::Value>(&bytes).context("manifest is not valid JSON")?;
    let signature = sign_bytes(key, &bytes);
    let target = out.map(Path::to_path_buf).unwrap_or_else(|| {
        let mut path = manifest.to_path_buf();
        path.set_extension("sig");
        path
    });
    std::fs::write(&target, format!("{signature}\n"))?;
    println!("{}  signed {} bytes", target.display(), bytes.len());
    Ok(())
}

fn sign_integrity(dir: &Path, key: &SigningKey) -> Result<()> {
    let mut entries = BTreeMap::new();
    for name in INTEGRITY_FILES {
        let path = dir.join(name.replace('/', std::path::MAIN_SEPARATOR_STR));
        if !path.is_file() {
            bail!("sealed file is missing: {}", path.display());
        }
        entries.insert(name.to_string(), file_sha256(&path)?);
    }
    for name in OPTIONAL_FILES {
        let path = dir.join(name);
        if path.is_file() {
            entries.insert(name.to_string(), file_sha256(&path)?);
        }
    }
    let payload = serde_json::to_vec(&entries)?;
    let seal_path = dir.join("integrity.json");
    let signature_path = dir.join("integrity.sig");
    std::fs::write(&seal_path, &payload)?;
    std::fs::write(&signature_path, format!("{}\n", sign_bytes(key, &payload)))?;
    println!("{}  {} sealed files", seal_path.display(), entries.len());
    println!("{}", signature_path.display());
    Ok(())
}

fn verify_manifest(manifest: &Path, signature: &Path) -> Result<()> {
    let bytes = std::fs::read(manifest)?;
    let signature = std::fs::read_to_string(signature)?;
    let key = registry::version_public_key_hex();
    let raw_key = hex::decode(key.trim())?;
    let key_bytes: [u8; 32] = raw_key
        .try_into()
        .map_err(|_| anyhow::anyhow!("embedded public key is not 32 bytes"))?;
    let verifying = ed25519_dalek::VerifyingKey::from_bytes(&key_bytes)?;
    let raw_signature =
        base64::engine::general_purpose::STANDARD.decode(signature.trim().as_bytes())?;
    let parsed = ed25519_dalek::Signature::from_slice(&raw_signature)?;
    verifying
        .verify_strict(&bytes, &parsed)
        .map_err(|_| anyhow::anyhow!("signature does not verify against the embedded key"))?;
    println!("signature verified against embedded Vesper version key");
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Keygen { out_dir } => keygen(&out_dir),
        Command::Sign { manifest, out, key } => {
            let signer = load_signer(key.as_deref())?;
            sign_manifest(&manifest, out.as_deref(), &signer)
        }
        Command::Integrity { dir, key } => {
            let signer = load_signer(key.as_deref())?;
            sign_integrity(&dir, &signer)
        }
        Command::Verify {
            manifest,
            signature,
        } => verify_manifest(&manifest, &signature),
        Command::PublicKey => {
            println!("{}", registry::version_public_key_hex());
            Ok(())
        }
        Command::SocialsSeal => {
            println!("{}", registry::socials_digest());
            Ok(())
        }
    }
}

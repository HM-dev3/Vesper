use std::fs;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use ed25519_dalek::SigningKey;

fn main() -> Result<()> {
    let mut out_dir = PathBuf::from("keys");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out-dir" => {
                out_dir =
                    PathBuf::from(args.next().context("--out-dir requires a directory path")?);
            }
            "--help" | "-h" => {
                println!(
                    "manifest-keygen --out-dir <dir>\n\n\
                     Writes manifest_signing_key.hex (0600) and manifest_public_key.hex.\n\
                     Then update SIGNING_PUBLIC_KEY_HEX in rust_core/src/manifest.rs,\n\
                     rebuild clients, and set the NODE_SIGNING_KEY_HEX Actions secret."
                );
                return Ok(());
            }
            other => bail!("unknown argument {other}; use --help"),
        }
    }

    let private_path = out_dir.join("manifest_signing_key.hex");
    if private_path.exists() {
        bail!(
            "refusing to overwrite existing signing key at {}",
            private_path.display()
        );
    }

    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed)
        .map_err(|error| anyhow::anyhow!("OS randomness unavailable: {error}"))?;
    let key = SigningKey::from_bytes(&seed);
    let public = key.verifying_key().to_bytes();
    let key_id = vpn_core::signing_key_id_hex(&public);

    fs::create_dir_all(&out_dir).with_context(|| format!("creating {}", out_dir.display()))?;
    fs::write(&private_path, format!("{}\n", hex::encode(seed)))
        .with_context(|| format!("writing {}", private_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&private_path, fs::Permissions::from_mode(0o600))?;
    }
    let public_path = out_dir.join("manifest_public_key.hex");
    fs::write(&public_path, format!("{}\n", hex::encode(public)))
        .with_context(|| format!("writing {}", public_path.display()))?;

    println!("private seed: {}", private_path.display());
    println!("public key:   {}", public_path.display());
    println!("key id:       {key_id}");
    println!(
        "\nRequired manual steps:\n\
         1. Replace SIGNING_PUBLIC_KEY_HEX in rust_core/src/manifest.rs with the new public key.\n\
         2. Rebuild every client (the app pins the key at compile time).\n\
         3. set NODE_SIGNING_KEY_HEX from the private seed in GitHub Actions secrets.\n\
         4. Back the private seed up offline and delete the local copy when done."
    );
    Ok(())
}

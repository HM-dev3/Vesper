use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

pub const PINNED_ENGINE_VERSION: &str = "1.14.11";

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub const PINNED_ENGINE_SHA256: &str =
    "221a7ecb4e3caa723f77976ed4e085d625f54d776d1425492aeef4a90cb814d6";

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub const PINNED_ENGINE_SHA256: &str = "";

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
pub const PINNED_ENGINE_SHA256: &str = "";

// Binaries are hashed, not release archives. Verified against
// sing-box-1.14.10-linux-amd64.tar.gz (archive sha256
// 735c69efe07748af75f29ab5cb6c75b233980cc8591cb8439b037e2d1d1d00ef).
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const PINNED_ENGINE_SHA256: &str =
    "ad30edb02d7341fdadc7ec9d84e4a31206a001c6a6f99347bac3c3d1a18de39a";

#[cfg(not(any(
    all(target_os = "windows", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64"),
    all(target_os = "macos", target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "x86_64")
)))]
pub const PINNED_ENGINE_SHA256: &str = "";

#[derive(Debug, Clone)]
pub struct EngineInfo {
    pub path: PathBuf,
    pub version: String,
    pub sha256: String,
    pub masque_capable: bool,
    pub tun_capable: bool,
    pub elevated: bool,
}

impl EngineInfo {
    pub fn support(&self, message: Option<String>) -> crate::models::EngineSupport {
        crate::models::EngineSupport {
            available: true,
            binary_path: self.path.display().to_string(),
            version: self.version.clone(),
            sha256: self.sha256.clone(),
            hash_verified: true,
            masque_capable: self.masque_capable,
            tun_supported: self.tun_capable,
            elevated: self.elevated,
            message,
        }
    }
}

pub fn engine_binary_path() -> Result<PathBuf> {
    if let Ok(path) = std::env::var("VESPER_SING_BOX_BIN") {
        if !path.trim().is_empty() {
            return Ok(PathBuf::from(path));
        }
    }
    let executable = std::env::current_exe().context("resolving the app executable")?;
    let directory = executable
        .parent()
        .ok_or_else(|| anyhow::anyhow!("app executable has no parent directory"))?;
    let candidates = if cfg!(windows) {
        vec![directory.join("sing-box.exe")]
    } else {
        vec![directory.join("sing-box")]
    };
    for candidate in candidates {
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    bail!(
        "sing-box {PINNED_ENGINE_VERSION} is not bundled beside the app. Run app/tool/fetch_singbox_binaries.ps1 (Windows), fetch_singbox_binaries.sh (macOS) or fetch_singbox_binaries_linux.sh (Linux) before building."
    )
}

fn engine_cache() -> &'static std::sync::Mutex<Option<Result<EngineInfo, String>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<Result<EngineInfo, String>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

pub fn cached_engine() -> Result<EngineInfo> {
    let mut cache = engine_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(existing) = cache.as_ref() {
        return existing.clone().map_err(anyhow::Error::msg);
    }
    let result = discover_engine();
    let cached = match &result {
        Ok(info) => Ok(info.clone()),
        Err(error) => Err(format!("{error:#}")),
    };
    *cache = Some(cached);
    result
}

pub fn discover_engine() -> Result<EngineInfo> {
    let path = engine_binary_path()?;
    inspect_engine(&path)
}

pub fn inspect_engine(path: &Path) -> Result<EngineInfo> {
    let expected = PINNED_ENGINE_SHA256;
    if expected.is_empty() {
        bail!("no pinned sing-box binary hash is configured for this platform");
    }
    let sha256 = sha256_file(path)?;
    if !sha256.eq_ignore_ascii_case(expected) {
        bail!(
            "sing-box checksum mismatch: expected {expected}, got {sha256}. Refusing to launch an unverified engine."
        );
    }
    let mut version_command = Command::new(path);
    version_command.arg("version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        version_command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = version_command
        .output()
        .with_context(|| format!("running {} version", path.display()))?;
    if !output.status.success() {
        bail!("sing-box version exited with {}", output.status);
    }
    let raw = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let version = parse_engine_version(&raw)
        .ok_or_else(|| anyhow::anyhow!("could not parse the sing-box version output"))?;
    Ok(EngineInfo {
        path: path.to_path_buf(),
        masque_capable: version_at_least(&version, 1, 15),
        tun_capable: cfg!(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "android",
            target_os = "linux"
        )),
        elevated: is_elevated(),
        version,
        sha256,
    })
}

pub fn verify_engine_before_launch(engine: &EngineInfo) -> Result<()> {
    let sha256 = sha256_file(&engine.path)?;
    if !sha256.eq_ignore_ascii_case(&engine.sha256) {
        bail!(
            "refusing to launch {}: the binary changed after verification",
            engine.path.display()
        );
    }
    Ok(())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file =
        std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .with_context(|| format!("reading {}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn parse_engine_version(raw: &str) -> Option<String> {
    raw.lines()
        .find_map(|line| line.trim().strip_prefix("sing-box version "))
        .map(|value| value.trim().to_string())
}

pub fn version_at_least(raw: &str, major: u32, minor: u32) -> bool {
    let mut parts = raw.split('.');
    let first = parts.next().and_then(|part| part.parse::<u32>().ok());
    let second = parts.next().and_then(|part| {
        part.chars()
            .take_while(|character| character.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .ok()
    });
    matches!((first, second), (Some(first), Some(second)) if (first, second) >= (major, minor))
}

#[cfg(windows)]
pub fn is_elevated() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

#[cfg(target_os = "linux")]
pub fn is_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn is_elevated() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_parsing_and_capabilities() {
        assert_eq!(
            parse_engine_version("sing-box version 1.14.4\nEnvironment: go1.26\n").as_deref(),
            Some("1.14.4")
        );
        assert!(version_at_least("1.14.4", 1, 14));
        assert!(!version_at_least("1.14.4", 1, 15));
        assert!(version_at_least("1.15.0-beta.2", 1, 15));
        assert_eq!(parse_engine_version("nonsense"), None);
    }

    #[test]
    fn sha256_hashing_detects_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("engine.bin");
        std::fs::write(&path, b"verified").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            hex::encode(Sha256::digest(b"verified"))
        );
    }
}

use std::collections::BTreeMap;

use anyhow::{anyhow, Result};

use crate::integrity::PlatformCheck;

const REQUIRED_FILES: [&str; 5] = [
    "vesper.exe",
    "vpn_core.dll",
    "sing-box.exe",
    "wintun.dll",
    "data/app.so",
];

pub fn check() -> PlatformCheck {
    if cfg!(debug_assertions) {
        return PlatformCheck::pass();
    }
    match verify() {
        Ok(()) => PlatformCheck::pass(),
        Err(error) => PlatformCheck::fail(error.to_string()),
    }
}

fn verify() -> Result<()> {
    let executable = std::env::current_exe().map_err(|_| anyhow!("seal_missing"))?;
    let directory = executable.parent().ok_or_else(|| anyhow!("seal_missing"))?;
    let seal_path = directory.join("integrity.json");
    let signature_path = directory.join("integrity.sig");
    if !seal_path.is_file() || !signature_path.is_file() {
        return Err(anyhow!("seal_missing"));
    }
    let payload = std::fs::read(&seal_path).map_err(|_| anyhow!("seal_unreadable"))?;
    let signature =
        std::fs::read_to_string(&signature_path).map_err(|_| anyhow!("seal_unreadable"))?;
    if !crate::integrity::verify_release_signature(&payload, &signature) {
        return Err(anyhow!("seal_signature_invalid"));
    }
    let entries: BTreeMap<String, String> =
        serde_json::from_slice(&payload).map_err(|_| anyhow!("seal_invalid"))?;
    if entries.is_empty() {
        return Err(anyhow!("seal_invalid"));
    }
    for required in REQUIRED_FILES {
        let present = entries
            .keys()
            .any(|name| name.eq_ignore_ascii_case(required));
        if !present {
            return Err(anyhow!("seal_incomplete"));
        }
    }
    if debugger_attached() {
        return Err(anyhow!("debugger_attached"));
    }
    for (name, expected) in &entries {
        if name.contains("..") || name.starts_with('/') || name.starts_with('\\') {
            return Err(anyhow!("seal_invalid"));
        }
        if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(anyhow!("seal_invalid"));
        }
        let relative = name.replace('/', std::path::MAIN_SEPARATOR_STR);
        let path = directory.join(relative);
        if !path.is_file() {
            return Err(anyhow!("sealed_file_missing"));
        }
        let actual =
            crate::engine::sha256_file(&path).map_err(|_| anyhow!("sealed_file_unreadable"))?;
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            return Err(anyhow!("sealed_file_mismatch"));
        }
    }
    Ok(())
}

fn debugger_attached() -> bool {
    unsafe {
        if windows_sys::Win32::System::Diagnostics::Debug::IsDebuggerPresent() != 0 {
            return true;
        }
        let process = windows_sys::Win32::System::Threading::GetCurrentProcess();
        let mut present = 0i32;
        let rc = windows_sys::Win32::System::Diagnostics::Debug::CheckRemoteDebuggerPresent(
            process,
            &mut present,
        );
        rc != 0 && present != 0
    }
}

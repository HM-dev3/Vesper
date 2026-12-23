use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;
use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
};
use winreg::RegKey;

use crate::models::WindowsAppEntry;
use crate::windows_shell;

const UNINSTALL_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";

pub async fn installed_apps() -> Result<Vec<WindowsAppEntry>> {
    tokio::task::spawn_blocking(enumerate_blocking)
        .await
        .context("joining the installed-app enumerator")?
}

fn enumerate_blocking() -> Result<Vec<WindowsAppEntry>> {
    let mut seen = BTreeMap::<String, WindowsAppEntry>::new();
    for entry in start_menu_shortcuts().unwrap_or_default() {
        insert(&mut seen, entry);
    }
    for entry in registry_entries() {
        insert(&mut seen, entry);
    }
    for entry in common_executables() {
        insert(&mut seen, entry);
    }
    let mut result: Vec<WindowsAppEntry> = seen.into_values().collect();
    result.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
    });
    Ok(result)
}

fn insert(seen: &mut BTreeMap<String, WindowsAppEntry>, entry: WindowsAppEntry) {
    if entry.path.is_empty() || !Path::new(&entry.path).is_file() {
        return;
    }
    let key = entry.path.to_ascii_lowercase();
    seen.entry(key).or_insert(entry);
}

#[derive(Deserialize)]
struct ShortcutRow {
    name: String,
    path: String,
    source: String,
}

fn start_menu_shortcuts() -> Result<Vec<WindowsAppEntry>> {
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$shell = New-Object -ComObject WScript.Shell
$roots = @("$env:ProgramData\Microsoft\Windows\Start Menu\Programs", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs")
$seen = @{}
$rows = @()
foreach ($root in $roots) {
  if (-not (Test-Path $root)) { continue }
  Get-ChildItem -Path $root -Recurse -Filter *.lnk -ErrorAction SilentlyContinue | ForEach-Object {
    $target = $shell.CreateShortcut($_.FullName).TargetPath
    if ($target -and $target.ToLowerInvariant().EndsWith('.exe') -and -not $seen.ContainsKey($target.ToLowerInvariant())) {
      $seen[$target.ToLowerInvariant()] = $true
      $rows += [pscustomobject]@{ name = $_.BaseName; path = $target; source = 'start-menu' }
    }
  }
}
ConvertTo-Json -InputObject @($rows) -Compress -Depth 3
"#;
    let raw = windows_shell::powershell(script, Duration::from_secs(90))?;
    let value: serde_json::Value = match serde_json::from_str(raw.trim()) {
        Ok(value) => value,
        Err(_) => return Ok(Vec::new()),
    };
    let rows: Vec<ShortcutRow> = match value {
        serde_json::Value::Array(_) => serde_json::from_value(value).unwrap_or_default(),
        serde_json::Value::Object(_) => serde_json::from_value::<ShortcutRow>(value)
            .map(|row| vec![row])
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    Ok(rows
        .into_iter()
        .map(|row| WindowsAppEntry {
            name: row.name,
            path: row.path,
            source: if row.source.is_empty() {
                "start-menu".into()
            } else {
                row.source
            },
        })
        .collect())
}

fn registry_entries() -> Vec<WindowsAppEntry> {
    let mut entries = Vec::new();
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let root = RegKey::predef(hive);
            let Ok(key) = root.open_subkey_with_flags(UNINSTALL_KEY, KEY_READ | view) else {
                continue;
            };
            for name in key.enum_keys().flatten() {
                let Ok(entry) = key.open_subkey_with_flags(&name, KEY_READ | view) else {
                    continue;
                };
                if entry
                    .get_value::<u32, _>("SystemComponent")
                    .map(|value| value == 1)
                    .unwrap_or(false)
                {
                    continue;
                }
                let display_name: String = entry.get_value("DisplayName").unwrap_or_default();
                let icon: String = entry.get_value("DisplayIcon").unwrap_or_default();
                if display_name.trim().is_empty() {
                    continue;
                }
                let Some(path) = icon_path(&icon) else {
                    continue;
                };
                entries.push(WindowsAppEntry {
                    name: display_name.trim().to_string(),
                    path,
                    source: "registry".into(),
                });
            }
        }
    }
    entries
}

fn icon_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('@') || trimmed.contains('%') {
        return None;
    }
    let candidate = match trimmed.find(',') {
        Some(index) => &trimmed[..index],
        None => trimmed,
    }
    .trim()
    .trim_matches('"');
    if !candidate.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    Some(candidate.to_string())
}

fn common_executables() -> Vec<WindowsAppEntry> {
    let mut entries = Vec::new();
    let program_files = env_path("ProgramFiles");
    let program_files_x86 = env_path("ProgramFiles(x86)").or_else(|| program_files.clone());
    let local_app_data = env_path("LOCALAPPDATA");
    let candidates: Vec<(&str, Option<PathBuf>)> = vec![
        (
            "Google Chrome",
            program_files
                .as_ref()
                .map(|root| root.join("Google/Chrome/Application/chrome.exe")),
        ),
        (
            "Microsoft Edge",
            program_files_x86
                .as_ref()
                .map(|root| root.join("Microsoft/Edge/Application/msedge.exe")),
        ),
        (
            "Mozilla Firefox",
            program_files
                .as_ref()
                .map(|root| root.join("Mozilla Firefox/firefox.exe")),
        ),
        (
            "Steam",
            program_files_x86
                .as_ref()
                .map(|root| root.join("Steam/steam.exe")),
        ),
        (
            "Epic Games Launcher",
            program_files.as_ref().map(|root| {
                root.join("Epic Games/Launcher/Portal/Binaries/Win32/EpicGamesLauncher.exe")
            }),
        ),
        (
            "Riot Client",
            program_files_x86
                .as_ref()
                .map(|root| root.join("Riot Games/Riot Client/RiotClientServices.exe")),
        ),
        (
            "Discord",
            local_app_data.as_ref().and_then(|root| {
                let base = root.join("Discord");
                let entries = std::fs::read_dir(&base).ok()?;
                let mut best: Option<(String, PathBuf)> = None;
                for entry in entries.flatten() {
                    let folder = entry.file_name().to_string_lossy().to_string();
                    if !folder.starts_with("app-") {
                        continue;
                    }
                    let candidate = entry.path().join("Discord.exe");
                    if !candidate.is_file() {
                        continue;
                    }
                    if best
                        .as_ref()
                        .map(|(name, _)| folder > *name)
                        .unwrap_or(true)
                    {
                        best = Some((folder, candidate));
                    }
                }
                best.map(|(_, path)| path)
            }),
        ),
    ];
    for (name, path) in candidates {
        if let Some(path) = path {
            entries.push(WindowsAppEntry {
                name: name.to_string(),
                path: path.display().to_string(),
                source: "common".into(),
            });
        }
    }
    entries
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_paths_with_index_suffix_are_trimmed() {
        assert_eq!(
            icon_path("C:\\Apps\\Game.exe,0").as_deref(),
            Some("C:\\Apps\\Game.exe")
        );
        assert_eq!(
            icon_path("\"C:\\Apps\\Game.exe\"").as_deref(),
            Some("C:\\Apps\\Game.exe")
        );
        assert_eq!(icon_path("@C:\\icon.dll,-1"), None);
        assert_eq!(icon_path("C:\\icons\\app.ico"), None);
    }
}

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

use crate::windows_shell;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "Vesper";

pub fn kill_process(pid: u32) -> Result<()> {
    windows_shell::run_hidden(
        "taskkill.exe",
        &["/PID", &pid.to_string(), "/F"],
        Duration::from_secs(10),
    )
    .or_else(|_| Ok::<(), anyhow::Error>(()))
}

pub fn launch_at_startup() -> bool {
    read_run_value(RUN_VALUE)
}

pub fn set_launch_at_startup(enabled: bool) -> Result<bool> {
    write_run_value(RUN_VALUE, enabled)?;
    Ok(launch_at_startup())
}

fn read_run_value(name: &str) -> bool {
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_READ)
    else {
        return false;
    };
    key.get_value::<String, _>(name).is_ok()
}

fn write_run_value(name: &str, enabled: bool) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if enabled {
        let exe = std::env::current_exe().context("resolving vesper.exe")?;
        let key = hkcu
            .open_subkey_with_flags(RUN_KEY, KEY_WRITE)
            .context("opening the Windows startup registry key")?;
        key.set_value(name, &format!("\"{}\"", exe.display()))
            .context("writing the Windows startup registry value")?;
    } else {
        let key = hkcu
            .open_subkey_with_flags(RUN_KEY, KEY_WRITE)
            .context("opening the Windows startup registry key")?;
        match key.delete_value(name) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error).context("removing the Windows startup registry value"),
        }
    }
    Ok(())
}

pub fn relaunch_elevated(start: Option<&str>) -> Result<()> {
    let exe = std::env::current_exe().context("resolving vesper.exe")?;
    let action = start.unwrap_or("").trim();
    let arguments = if action.is_empty() {
        "'--elevated-instance'".to_string()
    } else {
        format!(
            "'--elevated-instance','--start={}'",
            action.replace('\'', "''")
        )
    };
    let script = format!(
        "$ErrorActionPreference='Stop'; Start-Process -FilePath '{}' -ArgumentList {} -Verb RunAs",
        exe.display().to_string().replace('\'', "''"),
        arguments
    );
    windows_shell::powershell(&script, Duration::from_secs(300))
        .context("opening the elevation prompt")?;
    Ok(())
}

pub fn choose_file(kind: FileKind) -> Result<Option<PathBuf>> {
    let filter = match kind {
        FileKind::Executable => "Programs (*.exe)|*.exe|All files (*.*)|*.*",
        FileKind::Image => {
            "Images (*.png;*.jpg;*.jpeg;*.bmp)|*.png;*.jpg;*.jpeg;*.bmp|All files (*.*)|*.*"
        }
    };
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '{}'; $d.CheckFileExists = $true; $d.RestoreDirectory = $true; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Out.Write($d.FileName) }}",
        filter
    );
    let raw = windows_shell::powershell(&script, Duration::from_secs(180))
        .context("opening the Windows file picker")?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    Ok(Some(PathBuf::from(trimmed)))
}

pub fn decode_qr_image(path: &Path) -> Result<String> {
    let image = image::open(path)
        .with_context(|| format!("opening {}", path.display()))?
        .to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(image);
    let grids = prepared.detect_grids();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            if !content.trim().is_empty() {
                return Ok(content);
            }
        }
    }
    bail!("no QR code was detected in the selected image")
}

pub fn clipboard_qr_image(temp_dir: &Path) -> Result<Option<String>> {
    std::fs::create_dir_all(temp_dir).ok();
    let path = temp_dir.join(format!("clipboard-qr-{}.png", crate::unix_now()));
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; $img = [System.Windows.Forms.Clipboard]::GetImage(); if ($img -ne $null) {{ $img.Save('{}', [System.Drawing.Imaging.ImageFormat]::Png); [Console]::Out.Write('saved') }}",
        path.display().to_string().replace('\'', "''")
    );
    let raw = windows_shell::powershell(&script, Duration::from_secs(60))
        .context("reading the clipboard image")?;
    if !raw.contains("saved") {
        return Ok(None);
    }
    let decoded = decode_qr_image(&path);
    let _ = std::fs::remove_file(&path);
    decoded.map(Some)
}

#[derive(Debug, Clone, Copy)]
pub enum FileKind {
    Executable,
    Image,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_round_trip_uses_a_private_value() {
        let name = "VesperStartupProbe";
        let before = read_run_value(name);
        write_run_value(name, !before).unwrap();
        assert_eq!(read_run_value(name), !before);
        write_run_value(name, before).unwrap();
        assert_eq!(read_run_value(name), before);
    }
}

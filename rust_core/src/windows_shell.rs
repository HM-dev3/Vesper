use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use base64::Engine as _;

const CREATE_NO_WINDOW: u32 = 0x08000000;

pub fn powershell(script: &str, timeout: Duration) -> Result<String> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(utf16le(script));
    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encoded,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = run_with_timeout(&mut command, timeout)?;
    if !output.status.success() {
        bail!(
            "PowerShell exited with {}: {}",
            output.status,
            stderr_tail(&output)
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn run_hidden(program: &str, args: &[&str], timeout: Duration) -> Result<()> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = run_with_timeout(&mut command, timeout)?;
    if !output.status.success() {
        bail!(
            "{program} exited with {}: {}",
            output.status,
            stderr_tail(&output)
        );
    }
    Ok(())
}

pub fn run_with_timeout(command: &mut Command, timeout: Duration) -> Result<Output> {
    use std::io::Read as _;
    let mut child = command
        .spawn()
        .context("spawning the Windows helper process")?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_thread = stdout_pipe.map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });
    let stderr_thread = stderr_pipe.map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child
            .try_wait()
            .context("polling the Windows helper process")?
        {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(handle) = stdout_thread {
                    let _ = handle.join();
                }
                if let Some(handle) = stderr_thread {
                    let _ = handle.join();
                }
                bail!("the Windows helper process exceeded {}s", timeout.as_secs());
            }
            None => std::thread::sleep(Duration::from_millis(25)),
        }
    };
    let stdout = stdout_thread
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    let stderr = stderr_thread
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

pub fn stderr_tail(output: &Output) -> String {
    let raw = String::from_utf8_lossy(&output.stderr);
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "no stderr".into();
    }
    trimmed
        .chars()
        .rev()
        .take(400)
        .collect::<String>()
        .chars()
        .rev()
        .collect()
}

fn utf16le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_encoding_matches_encoded_command_contract() {
        let bytes = utf16le("A");
        assert_eq!(bytes, vec![0x41, 0x00]);
    }

    #[cfg(windows)]
    #[test]
    fn powershell_round_trip_returns_stdout() {
        let value = powershell("[Console]::Out.Write('vesper-ok')", Duration::from_secs(20))
            .expect("PowerShell should run");
        assert_eq!(value, "vesper-ok");
    }
}

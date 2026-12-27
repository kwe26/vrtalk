//! Running a PowerShell command for her, during screen help only, with the user's approval.

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// Installers can be slow.
const LONGEST: Duration = Duration::from_secs(600);
/// The end of the output is what says how it went.
const OUTPUT_CHARS: usize = 4000;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// True only for commands that just look something up. Everything else is put to the user,
/// whatever the model thinks of it.
pub fn only_looks(command: &str) -> bool {
    // Nothing that could chain, redirect, substitute or call something else.
    if !command.chars().all(|c| c.is_ascii_alphanumeric() || " .-_+".contains(c)) {
        return false;
    }
    let words: Vec<String> = command.split_whitespace().map(str::to_lowercase).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let plain = |rest: &[&str]| rest.iter().all(|w| !w.starts_with('-'));
    match words.as_slice() {
        ["winget", "search" | "show" | "list", rest @ ..] => plain(rest),
        ["get-command" | "where.exe", name] => !name.starts_with('-'),
        ["get-process" | "get-service" | "ipconfig" | "hostname" | "systeminfo"] => true,
        [_, "--version"] => true,
        _ => false,
    }
}

/// Runs the command in the user's home folder and returns what it printed. `stop` ends it.
pub fn run(command: &str, stop: &AtomicBool) -> Result<String, String> {
    // Without this the output of other languages is garbled.
    let script = format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ProgressPreference = 'SilentlyContinue'; {command}");
    let mut shell = Command::new("powershell.exe");
    shell
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        // A question it asks cannot be answered, so it fails instead of waiting.
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    if let Some(home) = std::env::var_os("USERPROFILE") {
        shell.current_dir(home);
    }
    let mut child = shell.spawn().map_err(|e| format!("PowerShell did not start: {e}"))?;
    // Read as it comes, or a talkative command fills the pipe and stands still.
    let (send, output) = channel();
    let pipes: [Box<dyn Read + Send>; 2] = [Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
    for mut pipe in pipes {
        let send = send.clone();
        std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while let Ok(n @ 1..) = pipe.read(&mut chunk) {
                if send.send(chunk[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
    }
    drop(send);

    let started = Instant::now();
    let mut bytes: Vec<u8> = Vec::new();
    let ended = loop {
        while let Ok(more) = output.try_recv() {
            bytes.extend(more);
        }
        if bytes.len() > 100_000 {
            bytes.drain(..bytes.len() - 50_000);
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Ok(status);
        }
        if stop.load(Ordering::SeqCst) || started.elapsed() > LONGEST {
            // The whole tree, or an installer it started would carry on.
            let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).creation_flags(CREATE_NO_WINDOW).output();
            let _ = child.wait();
            break Err(if stop.load(Ordering::SeqCst) { "it was stopped" } else { "it ran too long and was stopped" });
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // What is still on its way; something left running in the background is not waited for.
    while let Ok(more) = output.recv_timeout(Duration::from_millis(500)) {
        bytes.extend(more);
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim();
    let tail: String = text.chars().skip(text.chars().count().saturating_sub(OUTPUT_CHARS)).collect();
    match ended {
        Ok(status) => Ok(format!("Exit code {}.\n{tail}", status.code().unwrap_or(-1))),
        Err(why) => Err(format!("The command did not finish: {why}.\n{tail}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lookups_run_unasked() {
        for command in ["git --version", "winget search vscode", "winget list", "Get-Command node", "ipconfig"] {
            assert!(only_looks(command), "{command}");
        }
        for command in [
            "winget install git", "rm -r C:\\x", "git --version; del x", "winget list > a.txt", "echo $(del x)",
            "Get-Content secrets.txt", "ipconfig /release", "winget show x --accept-source-agreements", "a.exe\n--version",
        ] {
            assert!(!only_looks(command), "{command}");
        }
    }

    #[test]
    fn output_and_exit_code_come_back_and_stop_works() {
        let out = run("Write-Output hello; exit 3", &AtomicBool::new(false)).unwrap();
        assert!(out.starts_with("Exit code 3.") && out.contains("hello"), "{out}");
        let started = Instant::now();
        assert!(run("Start-Sleep 30", &AtomicBool::new(true)).is_err());
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}

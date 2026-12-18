//! What differs between a Mac and a PC in running other programs and keeping files.

use std::ffi::OsStr;
use std::process::{Command, Stdio};

/// A program to run. On Windows without the black window a console program opens.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = start_of(program.as_ref());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[cfg(not(windows))]
fn start_of(program: &OsStr) -> Command {
    Command::new(program)
}

/// What npm installs is started by a small batch file, and Windows hands those no text of
/// more than one line, such as George's instructions. So what the file would start is
/// started directly.
#[cfg(windows)]
fn start_of(program: &OsStr) -> Command {
    let path = std::path::Path::new(program);
    let batch = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd"));
    let real = batch.then(|| std::fs::read_to_string(path).ok()).flatten().and_then(|text| behind(&text));
    let (Some(inside), Some(folder)) = (real, path.parent()) else { return Command::new(program) };
    let inside = folder.join(inside);
    if !inside.is_file() {
        return Command::new(program);
    }
    if inside.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Command::new(inside);
    }
    let beside = folder.join("node.exe");
    let node = if beside.is_file() { Some(beside) } else { crate::detect::find_tool("node") };
    let Some(node) = node else { return Command::new(program) };
    let mut cmd = Command::new(node);
    cmd.arg(inside);
    cmd
}

/// The program or script that npm's batch file starts, from the folder the file is in.
#[cfg(any(windows, test))]
fn behind(batch: &str) -> Option<String> {
    let line = batch.lines().rev().find(|l| l.contains("%*"))?;
    let inside = line.split('"').filter_map(|part| part.strip_prefix("%dp0%\\").or_else(|| part.strip_prefix("%~dp0\\"))).last()?;
    let ending = inside.rsplit('.').next()?.to_lowercase();
    ["exe", "js", "cjs", "mjs"].contains(&ending.as_str()).then(|| inside.trim_start_matches('\\').to_string())
}

/// Started in a group of its own, so `stop_group` takes what it started along with it.
pub fn own_group(cmd: &mut Command) -> &mut Command {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd
}

/// Stop a program started with `own_group`, and everything it started.
pub fn stop_group(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::killpg(pid as i32, libc::SIGTERM);
    }
    #[cfg(windows)]
    {
        let _ = command("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

/// Open a file, a folder or an address with whatever the user has for it.
pub fn open(target: &str) -> bool {
    #[cfg(target_os = "macos")]
    return Command::new("/usr/bin/open").arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    #[cfg(windows)]
    return crate::win::open(target);
}

/// A file only its owner may read. On Windows the user's own folders are that already.
pub fn private(options: &mut std::fs::OpenOptions) -> &mut std::fs::OpenOptions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

/// The same for a file or folder that's there, by its Unix permissions.
pub fn set_mode(path: &std::path::Path, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}

/// A message as it reads on this computer. They're written for a Mac; on a PC the same
/// one says PC, and PowerShell where a Mac has Terminal.
pub fn worded(text: &str) -> String {
    if cfg!(windows) {
        text.replace("this Mac", "this PC").replace("the Mac", "the PC").replace("Terminal", "PowerShell")
    } else {
        text.to_string()
    }
}

/// What the user calls this computer.
pub fn computer_name() -> String {
    #[cfg(target_os = "macos")]
    {
        let said = Command::new("/usr/sbin/scutil").args(["--get", "ComputerName"]).output();
        said.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
    }
    #[cfg(windows)]
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npm_batch_files_are_seen_through() {
        let exe = "@ECHO off\r\nGOTO start\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n";
        assert_eq!(behind(exe).as_deref(), Some("node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe"));
        let script = "IF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n)\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n";
        assert_eq!(behind(script).as_deref(), Some("node_modules\\@openai\\codex\\bin\\codex.js"));
        assert_eq!(behind("@echo off\r\necho hello %*\r\n"), None);
    }

    /// On Windows, against whatever npm put there: text of several lines gets through.
    #[cfg(windows)]
    #[test]
    fn several_lines_reach_a_program_npm_installed() {
        let Some(claude) = crate::detect::find_tool("claude") else { return };
        let out = command(claude).args(["--append-system-prompt", "one\ntwo \"three\"", "--version"]).output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("Claude Code"), "{out:?}");
    }
}

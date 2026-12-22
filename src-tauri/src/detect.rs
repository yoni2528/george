//! What's on this Mac: the agent CLIs George can drive, and the pieces voice needs.

use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;
use std::process::Stdio;
use std::sync::OnceLock;

use crate::sys;

use serde::Serialize;

use crate::whisper::{has_model, MODELS};

pub fn home_dir() -> String {
    std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default()
}

/// Where George keeps its models and other files.
pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    if let Ok(roaming) = std::env::var("APPDATA") {
        return PathBuf::from(roaming).join("George");
    }
    PathBuf::from(home_dir()).join("Library/Application Support/George")
}

/// The PATH of the user's login shell. Startup files print things ("Now using node
/// v22") and some never finish, so the answer is marked, and only waited for so long.
#[cfg(unix)]
fn shell_path() -> String {
    use std::io::Read;
    const MARK: &str = "__george_path__";
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let started = Command::new(shell)
        .args(["-lic", &format!("printf '%s' \"{MARK}$PATH{MARK}\"")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = started else { return String::new() };
    let Some(mut out) = child.stdout.take() else { return String::new() };
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = out.read_to_end(&mut text);
        let _ = tell.send(String::from_utf8_lossy(&text).into_owned());
    });
    let text = told.recv_timeout(std::time::Duration::from_secs(6)).unwrap_or_default();
    let _ = child.kill();
    let _ = child.wait();
    between(&text, MARK)
}

#[cfg(any(unix, test))]
fn between(text: &str, mark: &str) -> String {
    let path = text.split(mark).nth(1).unwrap_or_default();
    // fish prints its PATH with spaces between.
    if path.contains(':') { path.to_string() } else { path.replace(" /", ":/") }
}

/// An app opened from Finder gets a bare PATH, so the CLIs wouldn't be found. Ask
/// the user's login shell for theirs once, and add the usual install folders.
pub fn tools_path() -> String {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(usual_path).clone()
}

#[cfg(unix)]
fn usual_path() -> String {
    let home = home_dir();
    let from_shell = shell_path();
    let base = std::env::var("PATH").unwrap_or_default();
    // VoiceMode builds its own whisper.cpp; if it's there, no need for a second one.
    format!("{home}/.local/bin:{home}/.george/npm/bin:/opt/homebrew/bin:/usr/local/bin:{from_shell}:{base}:{home}/.opencode/bin:{home}/.grok/bin:{home}/.cursor/bin:{home}/.voicemode/services/whisper/build/bin")
}

/// On Windows every program gets the user's PATH, as it was when they signed in. What was
/// installed since is looked for where it usually goes.
#[cfg(windows)]
fn usual_path() -> String {
    let home = home_dir();
    let base = std::env::var("PATH").unwrap_or_default();
    let (roaming, local) = (std::env::var("APPDATA").unwrap_or_default(), std::env::var("LOCALAPPDATA").unwrap_or_default());
    format!(r"{home}\.local\bin;{home}\.george\npm;{home}\.george\whisper;{base};{roaming}\npm;{local}\agy\bin;{local}\Programs\nodejs;C:\Program Files\nodejs;{home}\.opencode\bin;{home}\.grok\bin;{local}\cursor-agent")
}

/// Full path of a command, if it's installed.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    // Windows runs these; a file with no ending may be a script for another shell.
    let endings: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    let path = tools_path();
    let found = std::env::split_paths(&path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .flat_map(|dir| endings.iter().map(move |ending| dir.join(format!("{name}{ending}"))))
        .find(|path| path.is_file());
    found
}

fn version(path: &PathBuf) -> String {
    sys::command(path)
        .arg("--version")
        .env("PATH", tools_path())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or_default().trim().to_string())
        .unwrap_or_default()
}

#[derive(Serialize)]
pub struct Harness {
    id: &'static str,
    name: &'static str,
    installed: bool,
    version: String,
    path: String,
    /// How to get it when it's missing, and to sign in, from Terminal.
    install: &'static str,
    sign_in: &'static str,
}

/// An agent CLI George can work through.
pub struct About {
    pub id: &'static str,
    pub name: &'static str,
    pub command: &'static str,
    /// Run in Terminal, these sign in, install it and bring it up to date.
    pub sign_in: &'static str,
    install: &'static str,
    pub update: &'static str,
}

const AGENTS: [About; 6] = [
    About { id: "claude", name: "Claude Code", command: "claude", sign_in: "claude", install: "curl -fsSL https://claude.ai/install.sh | bash", update: "claude update" },
    About { id: "codex", name: "Codex", command: "codex", sign_in: "codex login", install: "npm install -g @openai/codex", update: "npm install -g @openai/codex@latest" },
    About { id: "grok", name: "Grok", command: "grok", sign_in: "grok login", install: "curl -fsSL https://x.ai/cli/install.sh | bash", update: "grok update" },
    About { id: "gemini", name: "Gemini (Antigravity)", command: "agy", sign_in: "agy", install: "curl -fsSL https://antigravity.google/cli/install.sh | bash", update: "agy update" },
    About { id: "opencode", name: "OpenCode", command: "opencode", sign_in: "opencode auth login", install: "curl -fsSL https://opencode.ai/install | bash", update: "opencode upgrade" },
    About { id: "cursor", name: "Cursor CLI", command: "cursor-agent", sign_in: "cursor-agent login", install: "curl https://cursor.com/install -fsS | bash", update: "cursor-agent update" },
];

/// How to install each on Windows, from PowerShell.
fn on_windows(id: &str) -> &'static str {
    match id {
        "claude" => "irm https://claude.ai/install.ps1 | iex",
        "codex" => "npm install -g @openai/codex",
        "grok" => "irm https://x.ai/cli/install.ps1 | iex",
        "gemini" => "irm https://antigravity.google/cli/install.ps1 | iex",
        "cursor" => "irm 'https://cursor.com/install?win32=true' | iex",
        _ => "npm install -g opencode-ai",
    }
}

pub fn about(id: &str) -> &'static About {
    AGENTS.iter().find(|a| a.id == id).unwrap_or(&AGENTS[0])
}

fn harness(about: &'static About) -> Harness {
    let About { id, name, command, install, sign_in, .. } = about;
    let found = find_tool(command);
    Harness {
        id,
        name,
        installed: found.is_some(),
        version: found.as_ref().map(version).unwrap_or_default(),
        path: found.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        install: if cfg!(windows) { on_windows(id) } else { install },
        sign_in,
    }
}

#[derive(Serialize)]
pub struct ModelInfo {
    id: &'static str,
    name: &'static str,
    note: &'static str,
    bytes: u64,
    downloaded: bool,
    /// George runs it in itself: it needs no whisper.cpp.
    own: bool,
}

/// A model an agent can run on, and the effort levels it takes.
#[derive(Serialize, Default)]
pub struct AgentModel {
    pub id: String,
    pub name: String,
    pub efforts: Vec<String>,
    /// Whose it is, for a CLI that offers many companies' models.
    pub provider: String,
    /// It can't be shown pictures.
    pub blind: bool,
}

/// Codex keeps the list of models the account can use; read it rather than guess.
fn codex_models() -> Vec<AgentModel> {
    let path = PathBuf::from(home_dir()).join(".codex/models_cache.json");
    let Some(cache) = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else {
        return Vec::new();
    };
    cache["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| {
            let id = m["slug"].as_str()?.to_string();
            Some(AgentModel {
                name: m["display_name"].as_str().unwrap_or(&id).to_string(),
                efforts: m["supported_reasoning_levels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e["effort"].as_str().or_else(|| e.as_str()).map(str::to_string))
                    .collect(),
                id,
                ..Default::default()
            })
        })
        .collect()
}

/// Claude's models, by the exact id Claude Code takes, named with their version so
/// it's clear which one is running. Claude Code has no way to list them, so this
/// list is kept by hand and needs a line when a new model comes out.
fn claude_models() -> Vec<AgentModel> {
    let efforts: Vec<String> = ["low", "medium", "high", "xhigh", "max"].iter().map(|e| e.to_string()).collect();
    [
        ("claude-fable-5-2", "Fable 5.2"),
        ("claude-opus-5-5", "Opus 5.5"),
        ("claude-sonnet-5-5", "Sonnet 5.5"),
        ("claude-haiku-5-5", "Haiku 5.5"),
    ]
        .iter()
        .map(|(id, name)| AgentModel { id: id.to_string(), name: name.to_string(), efforts: efforts.clone(), ..Default::default() })
        .collect()
}

#[derive(Serialize)]
pub struct Machine {
    claude_models: Vec<AgentModel>,
    codex_models: Vec<AgentModel>,
    harnesses: Vec<Harness>,
    /// whisper.cpp's server, which local transcription runs on.
    whisper_server: bool,
    /// What installs whisper.cpp is here: Homebrew on a Mac, nothing more on Windows.
    homebrew: bool,
    models: Vec<ModelInfo>,
    /// Voices the Mac can speak with: (name, locale).
    voices: Vec<(String, String)>,
    /// agent-desktop lets the agent see, click and type in other apps. Empty when
    /// it isn't installed.
    agent_desktop: String,
    /// "mac" or "windows".
    system: &'static str,
    /// npm, which installs agent-desktop.
    npm: bool,
    home: String,
    /// The Mac's own language, e.g. "he" or "en".
    language: String,
}

/// Voices of `say`, one per line as `Name   locale  # sample`. Novelty voices are
/// left out: nobody wants answers read by Bubbles.
#[cfg(target_os = "macos")]
fn system_voices() -> Vec<(String, String)> {
    const NOVELTY: &[&str] = &[
        "Albert", "Bad News", "Bahh", "Bells", "Boing", "Bubbles", "Cellos", "Wobble", "Good News", "Jester",
        "Organ", "Superstar", "Trinoids", "Whisper", "Zarvox", "Junior", "Ralph", "Fred", "Kathy",
    ];
    let Ok(out) = Command::new("/usr/bin/say").args(["-v", "?"]).output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let head = line.split('#').next()?;
            let locale = head.split_whitespace().last()?.to_string();
            let name = head.trim_end().strip_suffix(&locale)?.trim().to_string();
            (!name.is_empty() && !NOVELTY.contains(&name.as_str())).then_some((name, locale))
        })
        .collect()
}

#[cfg(windows)]
fn system_voices() -> Vec<(String, String)> {
    crate::win::voices()
}

#[cfg(windows)]
pub fn system_language() -> String {
    crate::win::language()
}

#[cfg(target_os = "macos")]
pub fn system_language() -> String {
    Command::new("/usr/bin/defaults")
        .args(["read", "-g", "AppleLanguages"])
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split('"')
                .nth(1)
                .map(|tag| tag.split('-').next().unwrap_or("en").to_lowercase())
        })
        .unwrap_or_else(|| "en".into())
}

fn look() -> Machine {
    Machine {
        claude_models: claude_models(),
        codex_models: codex_models(),
        // Each is asked its version, which takes a moment: all at once.
        harnesses: std::thread::scope(|s| {
            let asked: Vec<_> = AGENTS.iter().map(|a| s.spawn(move || harness(a))).collect();
            asked.into_iter().filter_map(|h| h.join().ok()).collect()
        }),
        whisper_server: find_tool("whisper-server").is_some(),
        homebrew: cfg!(windows) || find_tool("brew").is_some(),
        models: MODELS
            .iter()
            .map(|m| ModelInfo { id: m.id, name: m.name, note: m.note, bytes: m.bytes, downloaded: has_model(m.id), own: m.own() })
            .collect(),
        voices: system_voices(),
        agent_desktop: find_tool("agent-desktop").map(|p| version(&p)).unwrap_or_default(),
        system: if cfg!(windows) { "windows" } else { "mac" },
        npm: find_tool("npm").is_some(),
        home: home_dir(),
        language: system_language(),
    }
}

/// Look the machine over. Runs a few commands, so off the main thread.
#[tauri::command]
pub async fn detect_machine() -> Result<Machine, String> {
    tauri::async_runtime::spawn_blocking(look).await.map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct Offer {
    id: &'static str,
    models: Vec<AgentModel>,
    signed_in: bool,
}

/// The models of the agents that have to be asked for them, which can take seconds.
#[tauri::command]
pub async fn agent_models() -> Result<Vec<Offer>, String> {
    use crate::acp::{models, Cli};
    tauri::async_runtime::spawn_blocking(|| {
        std::thread::scope(|s| {
            let asked: Vec<_> = [Cli::Grok, Cli::Gemini, Cli::Opencode, Cli::Cursor]
                .into_iter()
                .filter(|cli| find_tool(about(cli.id()).command).is_some())
                .map(|cli| {
                    s.spawn(move || {
                        let (models, signed_in) = models(cli);
                        Offer { id: cli.id(), models, signed_in }
                    })
                })
                .collect();
            asked.into_iter().filter_map(|o| o.join().ok()).collect()
        })
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_found_among_what_a_shell_prints() {
        assert_eq!(between("Now using node v22\n@/a/bin:/b c/bin@bye", "@"), "/a/bin:/b c/bin");
        assert_eq!(between("@/a/bin /b/bin@", "@"), "/a/bin:/b/bin");
        assert_eq!(between("nothing here", "@"), "");
    }

    #[test]
    fn cursor_cli_uses_its_own_binary_and_commands() {
        let info = about("cursor");
        assert_eq!((info.id, info.command, info.sign_in, info.update), ("cursor", "cursor-agent", "cursor-agent login", "cursor-agent update"));
        assert_eq!(on_windows("cursor"), "irm 'https://cursor.com/install?win32=true' | iex");
    }
}

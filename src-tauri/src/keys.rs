//! An API key of the user's own, instead of signing the agent in. Each agent's program is
//! handed its company's key as it starts, in the way that program takes one, with nothing
//! of the user's own sign-in or settings changed. Keys are kept in a file only the user can
//! read, and are never given back to the windows: they're told whether there is one, and
//! how it ends.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::detect::data_dir;
use crate::{chat, live, sys};

/// Whose keys George can keep, by the agent that is that company's own.
const KINDS: &[&str] = &["claude", "codex", "grok", "gemini", "cursor"];

/// A provider of Codex's that reads the key from its environment. Its own "openai" one
/// wants the sign-in, and can't be changed.
const CODEX_PROVIDER: &str = "george_api_key";

static ONE: Mutex<()> = Mutex::new(());

fn file() -> PathBuf {
    data_dir().join("keys.json")
}

fn all() -> HashMap<String, String> {
    std::fs::read_to_string(file()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// The key kept for this agent, if there is one.
fn kept(harness: &str) -> Option<String> {
    all().remove(harness).filter(|key| !key.is_empty())
}

/// Hand the agent its key as it starts: call this before its own arguments are added,
/// since what's added here has to come before the name of what it's to do. Without a key
/// nothing is added, and the agent is left to its own sign-in.
pub fn give(cmd: &mut Command, harness: &str) {
    // OpenCode has no company of its own: it gets every key there is, each under the name
    // that company's models are looked for by.
    if harness == "opencode" {
        for (company, variables) in [("claude", &["ANTHROPIC_API_KEY"][..]), ("codex", &["OPENAI_API_KEY"]), ("grok", &["XAI_API_KEY"]), ("gemini", &["GOOGLE_GENERATIVE_AI_API_KEY", "GEMINI_API_KEY"])] {
            if let Some(key) = kept(company) {
                for variable in variables {
                    cmd.env(variable, &key);
                }
            }
        }
        return;
    }
    let Some(key) = kept(harness) else { return };
    match harness {
        "claude" => {
            cmd.env("ANTHROPIC_API_KEY", key);
        }
        "codex" => {
            cmd.env("OPENAI_API_KEY", key);
            for (field, value) in [("name", "\"OpenAI\""), ("base_url", "\"https://api.openai.com/v1\""), ("env_key", "\"OPENAI_API_KEY\""), ("wire_api", "\"responses\""), ("requires_openai_auth", "false")] {
                cmd.args(["-c", &format!("model_providers.{CODEX_PROVIDER}.{field}={value}")]);
            }
            cmd.args(["-c", &format!("model_provider=\"{CODEX_PROVIDER}\"")]);
        }
        // Used when Grok isn't signed in: a sign-in of its own comes first with it.
        "grok" => {
            cmd.env("XAI_API_KEY", key);
        }
        // It takes a key only when told to for this run; its settings file is left alone.
        "gemini" => {
            cmd.env("GEMINI_API_KEY", key).args(["--settings", r#"{"modelProvider":"gemini"}"#]);
        }
        "cursor" => {
            cmd.env("CURSOR_API_KEY", key);
        }
        _ => {}
    }
}

#[derive(Serialize)]
pub struct Kept {
    set: bool,
    /// Its last four characters, to tell one key from another.
    ending: String,
}

fn status(harness: &str) -> Kept {
    match kept(harness) {
        Some(key) => Kept { set: true, ending: key.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect() },
        None => Kept { set: false, ending: String::new() },
    }
}

#[tauri::command]
pub fn key_status(harness: String) -> Kept {
    status(&harness)
}

/// Keep a key, or with an empty one forget it. Agents already running were started with
/// the old one, so they're stopped: the next message starts another.
#[tauri::command]
pub fn key_set(app: AppHandle, harness: String, key: String) -> Result<Kept, String> {
    if !KINDS.contains(&harness.as_str()) {
        return Err("George can't keep a key for that agent.".into());
    }
    let key = key.trim().to_string();
    if key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("That doesn't look like a key: it has spaces in it.".into());
    }
    {
        let _one = ONE.lock().map_err(|e| e.to_string())?;
        let mut keys = all();
        if key.is_empty() {
            keys.remove(&harness);
        } else {
            keys.insert(harness.clone(), key);
        }
        // Written beside the old file and swapped in whole, like the chats.
        let fresh = file().with_extension("new");
        std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
        let text = serde_json::to_string(&keys).map_err(|e| e.to_string())?;
        let mut out = sys::private(std::fs::OpenOptions::new().create(true).write(true).truncate(true)).open(&fresh).map_err(|e| e.to_string())?;
        out.write_all(text.as_bytes()).and_then(|()| out.sync_all()).map_err(|e| e.to_string())?;
        // One left from before may have been readable by others.
        let _ = sys::set_mode(&fresh, 0o600);
        std::fs::rename(&fresh, file()).map_err(|e| e.to_string())?;
    }
    app.state::<chat::Turns>().stop_all();
    live::close();
    crate::note(&format!("key for {harness} {}", if status(&harness).set { "kept" } else { "forgotten" }));
    Ok(status(&harness))
}

/// What the company said of a key. `rejected` only when it said no: not reaching it says
/// nothing about the key.
#[derive(Serialize)]
pub struct Checked {
    ok: bool,
    rejected: bool,
    text: String,
}

/// Ask the company whether a key is good: the one given, before it's kept, or else the one
/// that's kept. Costs nothing: it lists models.
#[tauri::command]
pub async fn key_check(harness: String, key: Option<String>) -> Result<Checked, String> {
    let key = key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).or_else(|| kept(&harness)).ok_or("There's no key to check.")?;
    let client = reqwest::Client::new();
    let (who, asked) = match harness.as_str() {
        "claude" => ("Anthropic", client.get("https://api.anthropic.com/v1/models?limit=1").header("x-api-key", key).header("anthropic-version", "2023-06-01")),
        "codex" => ("OpenAI", client.get("https://api.openai.com/v1/models").bearer_auth(key)),
        "grok" => ("xAI", client.get("https://api.x.ai/v1/models").bearer_auth(key)),
        "gemini" => ("Google", client.get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=1").header("x-goog-api-key", key)),
        "cursor" => ("Cursor", client.get("https://api.cursor.com/v0/me").basic_auth(key, Some(""))),
        _ => return Err("George can't check a key for that agent.".into()),
    };
    let said = |ok, rejected, text: String| Ok(Checked { ok, rejected, text });
    let Ok(answer) = asked.timeout(Duration::from_secs(15)).send().await else {
        return said(false, false, format!("Couldn't reach {who} to check the key. Check the internet connection."));
    };
    match answer.status().as_u16() {
        200 => said(true, false, format!("{who} accepts this key.")),
        // Google answers a key it doesn't know with 400.
        400 | 401 => said(false, true, format!("{who} doesn't know this key. Check that all of it was copied.")),
        403 => said(false, true, format!("{who} knows this key, but it isn't allowed to do this.")),
        other => said(false, false, format!("{who} answered with an error ({other}). Try again in a moment.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_with_no_key_is_started_as_it_was() {
        let mut cmd = Command::new("true");
        give(&mut cmd, "no-such-agent");
        assert_eq!((cmd.get_envs().count(), cmd.get_args().count()), (0, 0));
    }

    #[test]
    fn cursor_keys_are_supported() {
        assert!(KINDS.contains(&"cursor"));
    }
}

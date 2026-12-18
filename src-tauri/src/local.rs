//! Things George does itself, with no model in the way: scroll, press keys, type,
//! click, open an app, press a named button. A spoken "scroll down" lands in a few
//! milliseconds this way, where asking an agent takes a second or more.

use std::process::Stdio;

use serde::Deserialize;

use crate::detect::{find_tool, home_dir, tools_path};
use crate::pointer::desktop;
use crate::sys;

#[cfg(target_os = "macos")]
#[path = "local_mac.rs"]
mod os;
#[cfg(windows)]
use crate::win as os;

pub use os::{bring_up, drag, focus, front_address, front_app, front_window_centre, learn_layout, move_to, press_at, typing_is_secret};

/// The key's code on the keyboard, by the name it's called in a combo.
fn key_code(name: &str) -> Option<u16> {
    let mut letters = name.chars();
    if let (Some(letter), None) = (letters.next(), letters.next()) {
        if let Some(key) = os::key_typing(letter) {
            return Some(key);
        }
    }
    Some(match name {
        "a" => 0, "s" => 1, "d" => 2, "f" => 3, "h" => 4, "g" => 5, "z" => 6, "x" => 7, "c" => 8, "v" => 9,
        "b" => 11, "q" => 12, "w" => 13, "e" => 14, "r" => 15, "y" => 16, "t" => 17, "1" => 18, "2" => 19,
        "3" => 20, "4" => 21, "6" => 22, "5" => 23, "=" | "plus" => 24, "9" => 25, "7" => 26, "-" | "minus" => 27,
        "8" => 28, "0" => 29, "]" => 30, "o" => 31, "u" => 32, "[" => 33, "i" => 34, "p" => 35,
        "return" | "enter" => 36, "l" => 37, "j" => 38, "'" => 39, "k" => 40, ";" => 41, "\\" => 42, "," => 43,
        "/" => 44, "n" => 45, "m" => 46, "." => 47, "tab" => 48, "space" => 49, "`" => 50,
        "delete" | "backspace" => 51, "escape" | "esc" => 53, "left" => 123, "right" => 124, "down" => 125,
        "up" => 126, "home" => 115, "end" => 119, "pageup" | "pgup" => 116, "pagedown" | "pgdn" => 121, "forwarddelete" | "forward-delete" | "del" => 117,
        "f1" => 122, "f2" => 120, "f3" => 99, "f4" => 118, "f5" => 96, "f6" => 97, "f7" => 98, "f8" => 100, "f9" => 101,
        "f10" => 109, "f11" => 103, "f12" => 111,
        "f13" => 105, "f14" => 107, "f15" => 113, "f16" => 106, "f17" => 64, "f18" => 79, "f19" => 80, "f20" => 90,
        "insert" | "ins" => 114, "capslock" => 57, "menu" | "apps" => 110,
        // A PC's own, which a Mac's keyboard has no code for: George's numbers for them.
        #[cfg(windows)]
        "printscreen" | "prtsc" | "prtscn" => 200,
        _ => return None,
    })
}

fn modifier(name: &str) -> Option<u64> {
    Some(match name {
        // Said for a Mac, where a PC has Ctrl.
        "cmd" | "command" | "primary" | "meta" if cfg!(windows) => 0x4_0000,
        "win" | "windows" => 0x10_0000,
        "cmd" | "command" | "primary" | "super" | "meta" => 0x10_0000,
        "shift" => 0x2_0000,
        "alt" | "option" | "opt" => 0x8_0000,
        "ctrl" | "control" => 0x4_0000,
        _ => return None,
    })
}

/// What does on a PC what these do on a Mac, where it isn't just Ctrl for Cmd.
#[cfg(windows)]
fn on_a_pc(combo: &str) -> &str {
    match combo {
        "cmd+q" => "alt+f4",
        "cmd+[" => "alt+left",
        "cmd+]" => "alt+right",
        "cmd+shift+[" => "ctrl+shift+tab",
        "cmd+shift+]" => "ctrl+tab",
        "cmd+m" | "cmd+h" => "win+down",
        "cmd+tab" => "alt+tab",
        "cmd+left" => "home",
        "cmd+right" => "end",
        "cmd+up" => "ctrl+home",
        "cmd+down" => "ctrl+end",
        "cmd+space" => "win+s",
        other => other,
    }
}

/// A combo such as "cmd+shift+]" as its modifier flags and key. None if any part
/// of it isn't a key George knows.
pub fn parse_combo(combo: &str) -> Option<(u64, u16)> {
    #[cfg(windows)]
    let combo = on_a_pc(&combo.trim().to_lowercase().replace("command", "cmd")).to_string();
    let mut flags = 0;
    let mut key = None;
    for part in combo.split('+').map(|p| p.trim().to_lowercase()) {
        if let Some(flag) = modifier(&part) {
            flags |= flag;
        } else if key.is_none() {
            key = Some(key_code(&part)?);
        } else {
            return None;
        }
    }
    // On a PC two of them do something by themselves: Win opens Start, and Alt goes to
    // the menus.
    #[cfg(windows)]
    if key.is_none() {
        return match flags {
            0x10_0000 => Some((0, 201)),
            0x8_0000 => Some((0, 202)),
            _ => None,
        };
    }
    key.map(|key| (flags, key))
}

pub fn press_combo(combo: &str) -> Result<(), String> {
    // "*" or "?" isn't a key by itself on every keyboard, but it can be typed.
    if combo.trim().chars().count() == 1 && parse_combo(combo).is_none() {
        return desktop::type_text(combo.trim());
    }
    let (flags, key) = parse_combo(combo).ok_or_else(|| format!("Not a key George knows: {combo}"))?;
    os::press(flags, key)
}

/// What the keyboard is in: the app (its bundle id; on Windows its program's name, such as
/// "chrome.exe"), and the role and names of the element. Read from the accessibility layer,
/// which is right even in a program with no event loop; what AppKit says there is whatever
/// was true when it started.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Focus {
    pub bundle: String,
    pub role: String,
    pub names: String,
}

#[tauri::command]
pub fn front_app_name() -> String {
    front_app()
}

/// What the user is looking at: the app in front, its window, the text they have
/// selected, and the field they're in. Read when they begin to speak, so "this",
/// "here" and "summarize it" mean something to the agent without it having to look.
#[derive(serde::Serialize, Default)]
pub struct FrontContext {
    pub app: String,
    pub window: String,
    /// The selected text, cut to a sensible length.
    pub selected: String,
    /// The kind of thing with the keyboard focus, e.g. "AXTextArea", and its label.
    pub focused: String,
}

#[tauri::command]
pub fn front_context() -> FrontContext {
    os::front_context()
}

/// Folders people ask for by name.
fn folder(name: &str) -> Option<String> {
    let home = home_dir();
    Some(match name {
        // By the names Windows itself finds them by, wherever they've been moved to.
        "downloads" | "הורדות" if cfg!(windows) => "shell:Downloads".to_string(),
        "documents" | "מסמכים" if cfg!(windows) => "shell:Personal".to_string(),
        "desktop" | "שולחן העבודה" if cfg!(windows) => "shell:Desktop".to_string(),
        "downloads" | "הורדות" => format!("{home}/Downloads"),
        "documents" | "מסמכים" => format!("{home}/Documents"),
        "desktop" | "שולחן העבודה" => format!("{home}/Desktop"),
        "applications" | "אפליקציות" | "יישומים" if cfg!(windows) => "shell:AppsFolder".to_string(),
        "applications" | "אפליקציות" | "יישומים" => "/Applications".to_string(),
        "home" | "בית" => home,
        _ => return None,
    })
}

/// The app meant by part of its name ("fl studio" for "FL Studio 2025"), if only one
/// fits. With several, guessing would open the wrong one.
fn the_one_app(said: &str, apps: Vec<(String, String)>) -> Option<(String, String)> {
    let said = said.to_lowercase();
    if said.chars().count() < 4 {
        return None;
    }
    let mut fits = apps.into_iter().filter(|(name, _)| {
        let name = name.to_lowercase();
        name.starts_with(&said) || name.contains(&format!(" {said}"))
    });
    let first = fits.next()?;
    fits.next().is_none().then_some(first)
}

pub fn open_exact(name: &str) -> bool {
    os::open_app(name)
}

/// Open an app, a well-known folder or a web address by name. Fails for a name macOS doesn't know,
/// which is the caller's cue to hand the request to an agent instead.
pub fn open_named(name: &str, with: &str) -> Result<String, String> {
    let wanted = name.trim();
    if wanted.is_empty() || wanted.starts_with('-') {
        return Err("nothing to open".into());
    }
    if let Some(site) = wanted.strip_prefix("https://") {
        let opened = if with.is_empty() { sys::open(wanted) } else { os::open_with(with, wanted) };
        return if opened {
            Ok(format!("Opened {}", site.trim_start_matches("www.")))
        } else {
            Err("couldn't open the address".into())
        };
    }
    if let Some(path) = folder(&wanted.to_lowercase()) {
        return if sys::open(&path) { Ok(format!("Opened {wanted}")) } else { Err("couldn't open the folder".into()) };
    }
    if os::open_app(wanted) {
        Ok(format!("Opened {wanted}"))
    } else if let Some((app, _)) = the_one_app(wanted, os::installed_apps()).filter(|(_, path)| sys::open(path)) {
        Ok(format!("Opened {app}"))
    } else {
        // Not an app: perhaps it's already open as a tab.
        crate::act::switch_tab(wanted).map(|title| format!("Opened the tab {title}")).map_err(|_| format!("no app or tab called {wanted}"))
    }
}

/// Press a control in the front app by what it's called, through the accessibility
/// layer: no screenshot, no model, and the real pointer stays where it is.
fn press_control(app: &str, name: &str) -> Result<String, String> {
    let binary = find_tool("agent-desktop").ok_or("agent-desktop isn't installed")?;
    if app.is_empty() {
        return Err("no app in front".into());
    }
    let run = |args: &[&str]| -> Option<serde_json::Value> {
        let mut cmd = sys::command(&binary);
        cmd.args(args).env("PATH", tools_path()).stdin(Stdio::null()).stderr(Stdio::null());
        serde_json::from_slice(&cmd.output().ok()?.stdout).ok()
    };
    let app = &crate::act::known_as(app);
    let found = run(&["find", "--app", app, "--name", name]).ok_or("couldn't look at the app")?;
    let matches = found.pointer("/data/matches").and_then(|m| m.as_array()).cloned().unwrap_or_default();
    // Only something that can be pressed, and only when it's clear which: with
    // several candidates an agent should look and choose.
    let wanted = name.to_lowercase();
    let pressable: Vec<&serde_json::Value> = matches
        .iter()
        .filter(|m| m["interactive"].as_bool().unwrap_or(false))
        .filter(|m| !m["states"].as_array().is_some_and(|s| s.iter().any(|x| x == "offscreen" || x == "disabled")))
        .collect();
    let exact: Vec<&&serde_json::Value> =
        pressable.iter().filter(|m| m["name"].as_str().is_some_and(|n| n.to_lowercase() == wanted)).collect();
    let chosen = match (exact.len(), pressable.len()) {
        (1, _) => *exact[0],
        (0, 1) => pressable[0],
        (0, 0) => return Err(format!("nothing called {name} in {app}")),
        _ => return Err(format!("more than one {name} in {app}")),
    };
    let target = chosen["ref_id"].as_str().ok_or("no handle for the control")?;
    // Said in passing, "press photo" mustn't press "Delete photo": the agent asks first.
    if crate::act::is_final(chosen["name"].as_str().unwrap_or_default()) {
        return Err("that needs asking first".into());
    }
    let clicked = run(&["click", target]).ok_or("couldn't press it")?;
    if clicked["ok"].as_bool().unwrap_or(false) {
        Ok(format!("Pressed {}", chosen["name"].as_str().unwrap_or(name)))
    } else {
        Err("the app didn't take the press".into())
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Action {
    /// Wheel lines; up is positive.
    Scroll { lines: i32 },
    /// A key combo such as "cmd+t".
    Keys { combo: String },
    Type { text: String },
    Click { right: bool, count: i64 },
    /// `with` is the app to open a web address in; empty for the usual browser.
    Open {
        name: String,
        #[serde(default)]
        with: String,
    },
    /// Take George's drawings off the screen.
    Erase,
    /// Press a control in `app` by its name.
    Control { app: String, name: String },
}

/// Do one of the local actions. The answer is a few words on what happened, for the
/// bar. An error means it wasn't done, and the request can still go to an agent.
#[tauri::command]
pub async fn local_run(app: tauri::AppHandle, action: Action) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Opening an app needs nothing; anything that types or clicks needs macOS's say-so.
        let needs_access = !matches!(action, Action::Open { .. } | Action::Control { .. } | Action::Erase);
        if needs_access && !crate::pointer::controller_pointer_permission(false) {
            return Err("George needs the Accessibility permission to do that. Settings → Shortcuts.".to_string());
        }
        match action {
            Action::Scroll { lines } => {
                // In a few steps, so the page glides instead of jumping.
                let step = if lines > 0 { 1 } else { -1 };
                for _ in 0..lines.unsigned_abs().min(60) {
                    desktop::scroll(step * 3)?;
                    std::thread::sleep(std::time::Duration::from_millis(6));
                }
                Ok(if lines > 0 { "Scrolled up" } else { "Scrolled down" }.to_string())
            }
            Action::Keys { combo } => press_combo(&combo).map(|()| format!("Pressed {combo}")),
            Action::Type { text } => desktop::type_text(&text).map(|()| "Typed".to_string()),
            Action::Click { right, count } => os::click_here(right, count.clamp(1, 3)).map(|()| "Clicked".to_string()),
            Action::Open { name, with } => open_named(&name, &with),
            Action::Erase => Ok(if crate::ink::erase(&app) { "Cleared" } else { "Nothing was drawn" }.to_string()),
            Action::Control { app, name } => press_control(&app, &name),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_of_a_name_opens_an_app_only_when_one_fits() {
        let apps = || ["FL Studio 2025", "Claude", "ClaudeNest", "Google Chrome"].map(|n| (n.to_string(), String::new())).to_vec();
        assert_eq!(the_one_app("fl studio", apps()).unwrap().0, "FL Studio 2025");
        assert_eq!(the_one_app("Chrome", apps()).unwrap().0, "Google Chrome");
        assert!(the_one_app("clau", apps()).is_none());
        assert!(the_one_app("fl", apps()).is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn combos_become_flags_and_a_key() {
        assert_eq!(parse_combo("cmd+t"), Some((0x10_0000, 17)));
        assert_eq!(parse_combo("Control+Shift+Tab"), Some((0x4_0000 | 0x2_0000, 48)));
        assert_eq!(parse_combo("return"), Some((0, 36)));
        assert_eq!(parse_combo("cmd+="), Some((0x10_0000, 24)));
    }

    #[cfg(windows)]
    #[test]
    fn combos_said_for_a_mac_work_on_a_pc() {
        assert_eq!(parse_combo("cmd+t"), Some((0x4_0000, 17)));
        assert_eq!(parse_combo("Command+Q"), Some((0x8_0000, 118)));
        assert_eq!(parse_combo("cmd+["), Some((0x8_0000, 123)));
        assert_eq!(parse_combo("win+e"), Some((0x10_0000, 14)));
        assert_eq!(parse_combo("ctrl+shift+Tab"), Some((0x4_0000 | 0x2_0000, 48)));
    }

    #[test]
    fn combos_george_cannot_press_are_refused() {
        assert_eq!(parse_combo("cmd+nosuchkey"), None);
        assert_eq!(parse_combo("cmd"), None);
        assert_eq!(parse_combo("a+b"), None);
    }
}

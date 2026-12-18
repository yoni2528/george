//! Teaching by showing: while recording, every click and keystroke the user makes on
//! the Mac is written down with what it touched (app, window, the element's role and
//! name from the accessibility tree), a screenshot after each click, and the app's
//! full tree the first time it's used. What they say meanwhile is noted between the
//! steps. When it stops, the steps go to the agent to learn from, and to save as a
//! routine. Password fields and George's own windows are left out.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::detect::{find_tool, home_dir, tools_path};

const CMD: u64 = 1 << 20;
const CTRL: u64 = 1 << 18;
const ALT: u64 = 1 << 19;
const SHIFT: u64 = 1 << 17;
/// More than this goes to the agent as a file to read rather than in the message.
const MESSAGE_LIMIT: usize = 24_000;

/// What one recording is collecting.
struct Take {
    dir: PathBuf,
    started: Instant,
    started_wall: u64,
    steps: Vec<Value>,
    /// Typed characters not yet written down as a step.
    typing: String,
    typing_app: String,
    /// Apps whose tree has been saved already.
    trees: Vec<String>,
    /// Whether macOS lets George take screenshots, and read the names of things.
    shots: bool,
    names: bool,
    /// Screenshots and trees still being written.
    writing: Arc<AtomicUsize>,
    /// Stops the event tap's run loop.
    stop: Option<Box<dyn FnOnce() + Send>>,
    /// The thread writing steps down; over once the tap is.
    writer: Option<JoinHandle<()>>,
}

#[derive(Default)]
pub struct TaskRecorder(Mutex<Option<Take>>);

/// What the tap saw, handed to the thread that writes it down.
pub enum Raw {
    Click { x: f64, y: f64, right: bool, count: i64 },
    Key { code: i64, flags: u64, text: String },
}

fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Recordings and routines live here: a short path, since agents use it in a shell.
/// Recordings hold pictures of the screen, so it's closed to other users of the Mac.
pub fn george_home() -> PathBuf {
    let home = PathBuf::from(home_dir()).join(".george");
    let _ = fs::create_dir_all(&home);
    let _ = crate::sys::set_mode(&home, 0o700);
    home
}

/// The talk shortcut is how you speak to George, not part of what's being shown.
static TALKING: AtomicBool = AtomicBool::new(false);
static TALKED_AT: AtomicU64 = AtomicU64::new(0);

pub fn talk_key(down: bool) {
    TALKING.store(down, Ordering::Relaxed);
    TALKED_AT.store(now_millis(), Ordering::Relaxed);
}

fn emit_state(app: &AppHandle, take: Option<&Take>) {
    let state = match take {
        Some(t) => json!({ "active": true, "since": t.started_wall, "steps": t.steps.len() }),
        None => json!({ "active": false, "since": 0, "steps": 0 }),
    };
    let _ = app.emit("recording:state", state);
}

/// Start recording. Returns what will be missing from it, if macOS withholds something.
#[tauri::command]
pub async fn recording_start(app: AppHandle) -> Result<String, String> {
    let recorder = app.state::<TaskRecorder>();
    // Held throughout, so two quick presses can't start two.
    let mut slot = recorder.0.lock().map_err(|e| e.to_string())?;
    if slot.is_some() {
        return Err("Already recording.".into());
    }
    let (tx, rx) = channel::<Raw>();
    let stop = os::listen(tx)?;
    let dir = george_home().join("recordings").join(stamp());
    if let Err(e) = fs::create_dir_all(dir.join("shots")).and_then(|_| fs::create_dir_all(dir.join("trees"))) {
        stop();
        return Err(e.to_string());
    }
    let handle_app = app.clone();
    let writer = std::thread::spawn(move || {
        for raw in rx {
            handle(&handle_app, raw);
        }
    });
    let (shots, names) = (os::can_see_screen(), os::can_read_names());
    *slot = Some(Take {
        dir,
        started: Instant::now(),
        started_wall: now_millis(),
        steps: Vec::new(),
        typing: String::new(),
        typing_app: String::new(),
        trees: Vec::new(),
        shots,
        names,
        writing: Arc::default(),
        stop: Some(stop),
        writer: Some(writer),
    });
    emit_state(&app, slot.as_ref());
    crate::note(&format!("recording: started, screenshots={shots} names={names}"));
    let mut missing = Vec::new();
    if !shots {
        missing.push("screenshots (Screen Recording)");
    }
    if !names {
        missing.push("the names of what you click (Accessibility)");
    }
    Ok(if missing.is_empty() {
        String::new()
    } else {
        format!("Recording without {}. Allow it for George under Privacy & Security to include it next time.", missing.join(" and "))
    })
}

/// Local time as 2026-12-15_15-02-11, without a date crate.
pub fn stamp() -> String {
    os::stamp().unwrap_or_else(|| now_millis().to_string())
}

fn push(take: &mut Take, mut step: Value) {
    step["n"] = json!(take.steps.len() + 1);
    step["t"] = json!(take.started.elapsed().as_secs_f64().round());
    take.steps.push(step);
}

/// Write something to the recording's folder off to the side, counted until it's done.
fn aside(take: &Take, work: impl FnOnce() + Send + 'static) {
    let writing = take.writing.clone();
    writing.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        work();
        writing.fetch_sub(1, Ordering::SeqCst);
    });
}

fn handle(app: &AppHandle, raw: Raw) {
    let recorder = app.state::<TaskRecorder>();
    match raw {
        Raw::Click { x, y, right, count } => {
            let el = os::element_at(x, y);
            if el.ours {
                return;
            }
            let Ok(mut guard) = recorder.0.lock() else { return };
            let Some(take) = guard.as_mut() else { return };
            flush_typing(take);
            let mut shot = String::new();
            if take.shots {
                shot = format!("shots/{:03}.jpg", take.steps.len() + 1);
                let path = take.dir.join(&shot);
                aside(take, move || os::take_shot(&path, x, y));
            }
            if !el.app.is_empty() && !take.trees.contains(&el.app) {
                take.trees.push(el.app.clone());
                let file = take.dir.join("trees").join(format!("{:02}-{}.json", take.trees.len(), safe(&el.app)));
                let name = el.app.clone();
                aside(take, move || save_tree(&name, &file));
            }
            push(
                take,
                json!({
                    "kind": if right { "right-click" } else if count >= 2 { "double-click" } else { "click" },
                    "x": x.round(), "y": y.round(),
                    "app": el.app, "window": el.window,
                    "role": if el.secret { "password field (what's typed there isn't recorded)" } else { el.role.as_str() },
                    "label": el.label, "inside": el.inside,
                    "shot": shot,
                }),
            );
            emit_state(app, Some(take));
        }
        Raw::Key { code, flags, text } => {
            let (app_name, ours) = os::frontmost();
            if ours {
                return;
            }
            let plain = flags & (CMD | CTRL) == 0;
            let typed = plain && key_name(code).is_none() && !text.is_empty() && !text.chars().any(char::is_control);
            if flags & (CMD | CTRL | ALT | SHIFT) != 0 || TALKING.load(Ordering::Relaxed) {
                // Was that the talk shortcut? Its own handler hears about it at about
                // the same moment, so a combination waits a beat to find out.
                if !typed || flags & ALT != 0 {
                    std::thread::sleep(Duration::from_millis(70));
                }
                let recent = now_millis().saturating_sub(TALKED_AT.load(Ordering::Relaxed)) < 250;
                if TALKING.load(Ordering::Relaxed) || (recent && flags & (CMD | CTRL | ALT) != 0) {
                    return;
                }
            }
            let Ok(mut guard) = recorder.0.lock() else { return };
            let Some(take) = guard.as_mut() else { return };
            if typed {
                if take.typing_app != app_name {
                    flush_typing(take);
                    take.typing_app = app_name;
                }
                take.typing.push_str(&text);
                return;
            }
            if code == 51 && flags & (CMD | CTRL | ALT) == 0 && take.typing.pop().is_some() {
                return;
            }
            flush_typing(take);
            let keys = combo(code, flags, &text);
            if keys.is_empty() {
                return;
            }
            push(take, json!({ "kind": "key", "keys": keys, "app": app_name }));
            emit_state(app, Some(take));
        }
    }
}

fn flush_typing(take: &mut Take) {
    if take.typing.is_empty() {
        return;
    }
    let text = std::mem::take(&mut take.typing);
    let app = take.typing_app.clone();
    push(take, json!({ "kind": "type", "text": text, "app": app }));
}

/// A key press by name, e.g. "cmd+shift+t". Empty when there's nothing to call it.
fn combo(code: i64, flags: u64, text: &str) -> String {
    // The character itself when it's a plain one; otherwise (another language, or a
    // control character) the letter printed on the key.
    let latin = text.len() == 1 && text.chars().all(|c| c.is_ascii_alphanumeric());
    let key = key_name(code)
        .or_else(|| if latin { None } else { letter(code) })
        .map(str::to_string)
        .unwrap_or_else(|| text.to_lowercase().chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string());
    if key.is_empty() {
        return key;
    }
    let mut parts: Vec<&str> = Vec::new();
    for (bit, name) in [(CTRL, "ctrl"), (ALT, "alt"), (SHIFT, "shift"), (CMD, "cmd")] {
        if flags & bit != 0 {
            parts.push(name);
        }
    }
    parts.push(&key);
    parts.join("+")
}

/// The letter or digit on a key, whichever language the keyboard is set to.
fn letter(code: i64) -> Option<&'static str> {
    const KEYS: [(i64, &str); 37] = [
        (0, "a"), (11, "b"), (8, "c"), (2, "d"), (14, "e"), (3, "f"), (5, "g"), (4, "h"), (34, "i"), (38, "j"),
        (40, "k"), (37, "l"), (46, "m"), (45, "n"), (31, "o"), (35, "p"), (12, "q"), (15, "r"), (1, "s"), (17, "t"),
        (32, "u"), (9, "v"), (13, "w"), (7, "x"), (16, "y"), (6, "z"), (29, "0"), (18, "1"), (19, "2"), (20, "3"),
        (21, "4"), (23, "5"), (22, "6"), (26, "7"), (28, "8"), (25, "9"), (49, "space"),
    ];
    KEYS.iter().find(|(c, _)| *c == code).map(|(_, name)| *name)
}

fn key_name(code: i64) -> Option<&'static str> {
    Some(match code {
        36 | 76 => "return",
        48 => "tab",
        51 => "delete",
        53 => "escape",
        117 => "forward-delete",
        123 => "left",
        124 => "right",
        125 => "down",
        126 => "up",
        115 => "home",
        119 => "end",
        116 => "pageup",
        121 => "pagedown",
        122 => "f1",
        120 => "f2",
        99 => "f3",
        118 => "f4",
        _ => return None,
    })
}

fn safe(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect()
}

/// The app's accessibility tree, as agent-desktop sees it, for the agent to find the
/// same elements again later.
fn save_tree(app: &str, file: &Path) {
    let Some(tool) = find_tool("agent-desktop") else { return };
    let out = crate::sys::command(tool).args(["snapshot", "--app", &crate::act::known_as(app)]).env("PATH", tools_path()).output();
    if let Ok(out) = out {
        let _ = fs::write(file, out.stdout);
    }
}

/// Something the user said while showing: it explains the steps around it.
#[tauri::command]
pub async fn recording_say(app: AppHandle, text: String) -> Result<(), String> {
    let recorder = app.state::<TaskRecorder>();
    let mut guard = recorder.0.lock().map_err(|e| e.to_string())?;
    let take = guard.as_mut().ok_or("Not recording.")?;
    flush_typing(take);
    push(take, json!({ "kind": "say", "text": text.trim() }));
    emit_state(&app, Some(take));
    Ok(())
}

/// End the tap, let what it already saw be written down, and hand over the take.
fn finish(app: &AppHandle) -> Result<Take, String> {
    let recorder = app.state::<TaskRecorder>();
    let (stop, writer) = {
        let mut guard = recorder.0.lock().map_err(|e| e.to_string())?;
        let take = guard.as_mut().ok_or("Not recording.")?;
        (take.stop.take().ok_or("Already stopping.")?, take.writer.take())
    };
    stop();
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    let mut take = recorder.0.lock().map_err(|e| e.to_string())?.take().ok_or("Not recording.")?;
    flush_typing(&mut take);
    emit_state(app, None);
    // Let the last screenshot and tree finish, within reason.
    let since = Instant::now();
    while take.writing.load(Ordering::SeqCst) > 0 && since.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(40));
    }
    crate::note(&format!("recording: ended with {} steps", take.steps.len()));
    Ok(take)
}

#[derive(Serialize)]
pub struct Recorded {
    /// The recording's folder; empty when nothing was recorded.
    folder: String,
    steps: usize,
    /// The steps, as the agent is to read them.
    text: String,
}

/// Stop, write it all down, and return it.
#[tauri::command]
pub async fn recording_stop(app: AppHandle) -> Result<Recorded, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let take = finish(&app)?;
        if take.steps.is_empty() {
            let _ = fs::remove_dir_all(&take.dir);
            return Ok(Recorded { folder: String::new(), steps: 0, text: String::new() });
        }
        let folder = take.dir.display().to_string();
        let secs = take.started.elapsed().as_secs();
        let mut md = format!("# Recording: {} steps over {}:{:02}\n\nFolder: {folder}\n", take.steps.len(), secs / 60, secs % 60);
        if take.shots {
            md.push_str("shots/ has a screenshot taken right after each click.\n");
        }
        if fs::read_dir(take.dir.join("trees")).is_ok_and(|mut d| d.next().is_some()) {
            md.push_str("trees/ has each app's accessibility tree from the first time it was used (agent-desktop snapshot JSON).\n");
        }
        if !take.names {
            md.push_str("Names of clicked elements are missing: George has no Accessibility permission.\n");
        }
        md.push('\n');
        for step in &take.steps {
            md.push_str(&describe(step));
            md.push('\n');
        }
        fs::write(take.dir.join("steps.json"), serde_json::to_string_pretty(&take.steps).unwrap_or_default()).map_err(|e| e.to_string())?;
        fs::write(take.dir.join("recording.md"), &md).map_err(|e| e.to_string())?;
        if md.len() > MESSAGE_LIMIT {
            let mut cut = MESSAGE_LIMIT;
            while !md.is_char_boundary(cut) {
                cut -= 1;
            }
            md.truncate(cut);
            md.push_str(&format!("\n…(cut short here: the rest is in {folder}/recording.md)\n"));
        }
        Ok(Recorded { folder, steps: take.steps.len(), text: md })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Stop and throw it away, screenshots and all.
#[tauri::command]
pub async fn recording_discard(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let take = finish(&app)?;
        fs::remove_dir_all(&take.dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
pub struct Routine {
    name: String,
    about: String,
}

/// The routines the agent has saved, with the first line of what each one says it does.
#[tauri::command]
pub async fn routines_list() -> Vec<Routine> {
    let Ok(dirs) = fs::read_dir(george_home().join("routines")) else { return Vec::new() };
    let mut found: Vec<Routine> = dirs
        .flatten()
        .filter_map(|d| {
            let text = fs::read_to_string(d.path().join("ROUTINE.md")).ok()?;
            let about = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#') && *l != "---").unwrap_or("");
            Some(Routine { name: d.file_name().to_string_lossy().into_owned(), about: about.chars().take(160).collect() })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn describe(step: &Value) -> String {
    let s = |k: &str| step.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let n = step.get("n").and_then(Value::as_u64).unwrap_or(0);
    let t = step.get("t").and_then(Value::as_f64).unwrap_or(0.0);
    let app = s("app");
    match s("kind").as_str() {
        "say" => format!("{n}. [{t}s] the user said: \"{}\"", s("text")),
        "type" => format!("{n}. [{t}s · {app}] typed \"{}\"", s("text")),
        "key" => format!("{n}. [{t}s · {app}] pressed {}", s("keys")),
        kind => {
            let mut line = format!("{n}. [{t}s · {app}] {kind} {}", s("role"));
            let label = s("label");
            if !label.is_empty() {
                line.push_str(&format!(" \"{label}\""));
            }
            let inside = s("inside");
            if !inside.is_empty() {
                line.push_str(&format!(" (in {inside})"));
            }
            let window = s("window");
            if !window.is_empty() {
                line.push_str(&format!(" · window \"{window}\""));
            }
            line.push_str(&format!(
                " · at {},{}",
                step.get("x").and_then(Value::as_f64).unwrap_or(0.0),
                step.get("y").and_then(Value::as_f64).unwrap_or(0.0)
            ));
            let shot = s("shot");
            if !shot.is_empty() {
                line.push_str(&format!(" · {shot}"));
            }
            line
        }
    }
}

/// Whether pictures of the screen show what's on it.
pub fn can_see_screen() -> bool {
    os::can_see_screen()
}

/// The same, asking macOS for it only if told to.
pub fn ask_for_accessibility() -> bool {
    os::ask_to_read_names()
}

pub fn sees_screen(request: bool) -> bool {
    os::sees_screen(request)
}

/// The apps with a window on screen now, whoever is in front.
pub fn apps_on_screen() -> Vec<String> {
    os::apps_on_screen()
}

/// The screen a point is on: x, y, width, height in points.
pub fn screen_bounds(x: f64, y: f64) -> Option<[f64; 4]> {
    os::screen_at(x, y)
}

/// What's at a point on screen.
pub fn element_at(x: f64, y: f64) -> Element {
    os::element_at(x, y)
}

/// What was clicked, from the accessibility tree.
#[derive(Default)]
pub struct Element {
    /// Whose it is; 0 when nothing could be told.
    pub pid: i32,
    pub app: String,
    pub window: String,
    pub role: String,
    pub subrole: String,
    pub label: String,
    /// The labelled element around it, when the clicked one has no name of its own.
    pub inside: String,
    /// What it sits in, from the inside out: role and name of each.
    pub around: Vec<(String, String)>,
    /// A password field: what's in it is never written down.
    pub secret: bool,
    /// One of George's own windows, which aren't part of what's being shown.
    pub ours: bool,
}

#[cfg(target_os = "macos")]
#[path = "recorder_mac.rs"]
mod os;
#[cfg(windows)]
use crate::win as os;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_read_as_sentences() {
        let click = json!({"n":1,"t":2.0,"kind":"click","x":10.0,"y":20.0,"app":"Mail","window":"Inbox","role":"AXButton","label":"Send","inside":"","shot":"shots/001.jpg"});
        assert_eq!(describe(&click), "1. [2s · Mail] click AXButton \"Send\" · window \"Inbox\" · at 10,20 · shots/001.jpg");
        let said = json!({"n":2,"t":3.0,"kind":"say","text":"this name changes"});
        assert_eq!(describe(&said), "2. [3s] the user said: \"this name changes\"");
    }

    #[test]
    fn shortcuts_are_named_by_key_whatever_the_layout() {
        // ⌘C on a Hebrew keyboard.
        assert_eq!(combo(8, CMD, "ב"), "cmd+c");
        // Sent by a script, with no real key behind it.
        assert_eq!(combo(0, CMD, "c"), "cmd+c");
        assert_eq!(combo(36, 0, "\r"), "return");
        assert_eq!(combo(48, CTRL | SHIFT, "\t"), "ctrl+shift+tab");
    }
}

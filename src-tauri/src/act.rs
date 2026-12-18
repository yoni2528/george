//! `george-act`: how an agent works an app when a job of its own needs it to. Work on the
//! screen is the live mode's (`live.rs`); this is for the agent that has the files, the
//! code or the research, and has to put something into an app at the end. Several steps
//! go in one command, and things are found by name, in the accessibility tree.
//!
//! It is George's own binary, started as `george act …` through a small script in
//! `~/.george/bin`. What can't be taken back is asked about in the bar, here as in live.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::detect::find_tool;
use crate::{confirm, local, now_ms, recorder};

const HELP: &str = r#"Usage: george-act --app "<app>" '<step>' ['<step>' ...]
Steps, done in order, stopping at the first that fails:
  open: <app, or https address>      bring up an app or a page
  click: <name>                      as the app calls it, e.g. 'click: Share'
  type: <text>                       into the field that has the keyboard
  key: <combo>                       e.g. key: cmd+l, key: return
  tab: <words in its title>          bring up a browser tab that's already open
  wait: <text>                       until this text is on screen (up to 10 seconds)
With no steps it lists what's on screen. Afterwards it says what appeared and what went.
A button that sends, pays or deletes is confirmed by the user in George's bar first.
george-act --confirm "<what is about to happen>" asks them the same way about anything else."#;

/// Where the agent finds `george-act`.
pub fn script_path() -> PathBuf {
    recorder::george_home().join("bin/george-act")
}

/// Write the script that starts this binary as `george-act`. Every launch, since the
/// app may have moved.
pub fn install_script() {
    let (Ok(me), Some(desk)) = (std::env::current_exe(), find_tool("agent-desktop")) else { return };
    let path = script_path();
    let beside = desk.parent().map(|d| d.display().to_string()).unwrap_or_default();
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(path.parent().unwrap_or(&path))?;
        // The shells agents use on Windows are Bash, which comes with Git, and its own.
        #[cfg(windows)]
        {
            let body = format!("@echo off\r\nchcp 65001 >nul\r\nset \"AGENT_DESKTOP={}\"\r\nset \"PATH={beside};%PATH%\"\r\n\"{}\" act %*\r\n", desk.display(), me.display());
            std::fs::write(path.with_extension("cmd"), body)?;
        }
        let quote = |p: &std::path::Path| format!("'{}'", p.display().to_string().replace('\\', "/").replace('\'', "'\\''"));
        let body = format!("#!/bin/sh\nAGENT_DESKTOP={} PATH=\"{beside}:$PATH\" exec {} act \"$@\"\n", quote(&desk), quote(&me));
        std::fs::write(&path, body)?;
        crate::sys::set_mode(&path, 0o755)
    };
    if let Err(e) = write() {
        crate::note(&format!("george-act not written: {e}"));
    }
}

/// Ends an error after which the action may have happened all the same.
const UNSURE: &str = "(it may have gone through: look before trying again)";

/// Run agent-desktop. The script passes on where it is: asking the login shell for
/// its PATH, as the app does, would cost each command half a second.
fn desk(args: &[&str]) -> Result<Value, String> {
    // A PC's agent-desktop knows an app by its program, and by its name finds nothing.
    let known: Vec<String> = args.iter().enumerate().map(|(i, a)| if i > 0 && args[i - 1] == "--app" { known_as(a) } else { a.to_string() }).collect();
    let args: Vec<&str> = known.iter().map(String::as_str).collect();
    // In the app itself there's no script to say where it is, but the PATH is known by then.
    let tool = std::env::var("AGENT_DESKTOP").ok().map(PathBuf::from).or_else(|| find_tool("agent-desktop")).ok_or("agent-desktop isn't installed")?;
    let out = crate::sys::command(tool).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().map_err(|e| e.to_string())?;
    let answer: Value = serde_json::from_slice(&out.stdout).map_err(|_| "agent-desktop gave no answer".to_string())?;
    if answer["ok"].as_bool().unwrap_or(false) {
        Ok(answer["data"].clone())
    } else {
        let error = &answer["error"];
        let why = error["message"].as_str().unwrap_or("agent-desktop failed");
        // It says itself whether trying again could do a thing twice.
        let safe = error["disposition"]["retry"].as_str().is_none_or(|r| r == "safe");
        Err(if safe { why.to_string() } else { format!("{why} {UNSURE}") })
    }
}

/// What agent-desktop knows an app by: its name on a Mac, and on a PC its program,
/// "chrome.exe" for Google Chrome.
pub fn known_as(app: &str) -> String {
    #[cfg(windows)]
    return crate::win::program_called(app);
    #[cfg(not(windows))]
    app.to_string()
}

#[derive(Clone)]
struct Window {
    id: String,
    title: String,
}

/// The app's window to work in: the one with the keyboard, or else its largest.
fn window_of(app: &str) -> Result<Window, String> {
    let all = desk(&["list-windows", "--app", app])?;
    let size = |w: &Value| w["bounds"]["width"].as_f64().unwrap_or(0.0) * w["bounds"]["height"].as_f64().unwrap_or(0.0);
    let best = all
        .as_array()
        .into_iter()
        .flatten()
        .filter(|w| w["visible"].as_bool().unwrap_or(false))
        .max_by(|a, b| {
            let rank = |w: &Value| (w["is_focused"].as_bool().unwrap_or(false), w["accessible"].as_bool().unwrap_or(false));
            rank(a).cmp(&rank(b)).then(size(a).total_cmp(&size(b)))
        })
        .ok_or_else(|| format!("{app} has no window open"))?;
    Ok(Window {
        id: best["id"].as_str().unwrap_or_default().to_string(),
        title: clean(best["title"].as_str().unwrap_or_default()),
    })
}

/// Names come with invisible direction marks in them.
pub fn clean(name: &str) -> String {
    let plain: String = name.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, PartialEq)]
struct Thing {
    role: String,
    name: String,
    handle: String,
    usable: bool,
}

impl Thing {
    /// Words on the screen, rather than something to press.
    fn is_text(&self) -> bool {
        self.handle.is_empty()
    }
}

/// What's in the window, by role and name: what can be worked, and what it says.
fn things_in(window: &Window) -> Vec<Thing> {
    fn walk(node: &Value, into: &mut Vec<Thing>) {
        let name = clean(node["name"].as_str().or(node["description"].as_str()).unwrap_or_default());
        let handle = node["ref_id"].as_str().or(node["ref"].as_str());
        let text = node["role"] == "statictext";
        if let (false, Some(handle)) = (name.is_empty(), if text { Some("") } else { handle }) {
            let states = node["states"].as_array().cloned().unwrap_or_default();
            into.push(Thing {
                role: node["role"].as_str().unwrap_or_default().to_string(),
                name,
                handle: handle.to_string(),
                usable: !text && !states.iter().any(|s| s == "offscreen" || s == "disabled"),
            });
        }
        for child in node["children"].as_array().into_iter().flatten() {
            walk(child, into);
        }
    }
    let mut found = Vec::new();
    if let Ok(data) = desk(&["snapshot", "--window-id", &window.id, "--compact", "--max-depth", "40"]) {
        walk(&data["tree"], &mut found);
    }
    found
}

/// The one thing this name means. An exact name beats part of one; when several fit
/// equally, none does.
fn named<'a>(things: &'a [Thing], name: &str) -> Result<Option<&'a Thing>, String> {
    let wanted = clean(name).to_lowercase();
    if wanted.is_empty() {
        return Ok(None);
    }
    let usable = || things.iter().filter(|t| t.usable);
    let exact: Vec<&Thing> = usable().filter(|t| t.name.to_lowercase() == wanted).collect();
    let part: Vec<&Thing> = usable().filter(|t| t.name.to_lowercase().contains(&wanted)).collect();
    // A menu and the button inside it are one thing called twice: different kinds of thing,
    // one right after the other.
    let one_thing = exact.len() == 2 && exact[0].role != exact[1].role && things.windows(2).any(|w| w.iter().all(|t| t.usable && t.name.to_lowercase() == wanted));
    if one_thing {
        return Ok(exact.first().copied());
    }
    match (exact.as_slice(), part.as_slice()) {
        ([one], _) | ([], [one]) => Ok(Some(one)),
        ([], []) => Ok(None),
        (many, _) if !many.is_empty() => Err(format!("{} things are called \"{name}\"", many.len())),
        (_, many) => Err(format!("several fit \"{name}\": {}", many.iter().take(6).map(|t| t.name.as_str()).collect::<Vec<_>>().join(", "))),
    }
}

/// Words on buttons that send something out, in full or, in Hebrew, as a stem. In the
/// languages people are likeliest to have their apps in; what's missing here is still
/// up to the model to ask about.
const SENDS: &[&str] = &[
    "send", "reply", "publish", "post", "submit", "confirm", "unsubscribe", "אשר", "אישור",
    "envoyer", "publier", "confirmer", "senden", "absenden", "veröffentlichen", "bestätigen", "enviar", "publicar", "confirmar", "invia", "pubblica",
    "conferma", "verzenden", "отправить", "опубликовать", "подтвердить", "إرسال", "نشر", "تأكيد", "发送", "发布", "确认", "送信", "投稿",
];
const SENDS_STEMS: &[&str] = &["שלח", "שלוח", "שליח", "פרסם", "פרסום"];
/// And on those that cost money or lose something for good.
const STRICT: &[&str] = &[
    "pay", "payment", "purchase", "buy", "checkout", "order", "subscribe", "donate", "transfer", "withdraw", "delete", "erase", "trash", "uninstall", "reset",
    "העבר", "העברה", "תרום", "הזמן",
    "payer", "acheter", "commander", "supprimer", "bezahlen", "kaufen", "bestellen", "löschen", "überweisen", "pagar", "comprar", "eliminar", "borrar",
    "excluir", "paga", "acquista", "elimina", "betalen", "kopen", "verwijderen", "оплатить", "купить", "удалить", "перевести", "دفع", "شراء", "حذف",
    "付款", "支付", "购买", "删除", "支払う", "購入", "削除",
];
const STRICT_STEMS: &[&str] = &["תשלום", "שלם", "קנה", "קניי", "רכיש", "מחק", "מחיק"];

/// Whether this is plainly a message going out and nothing more: the one thing that may
/// go ahead when a countdown ends. Anything else, in whatever words, waits for a press:
/// a number may be a sum, however it's written.
pub fn is_just_a_message(what: &str) -> bool {
    const MESSAGE: &[&str] = &["send", "reply", "envoyer", "senden", "enviar", "invia"];
    const MESSAGE_STEMS: &[&str] = &["שלח", "שלוח", "שליח", "להשיב", "לענות"];
    const MONEY: &[&str] = &["usd", "eur", "ils", "nis", "dollar", "dollars", "euro", "euros", "shekel", "shekels", "money", "btc", "bitcoin", "crypto", "שח", "שקל", "שקלים", "דולר", "דולרים", "יורו", "כסף", "ביט"];
    let sum = what.chars().any(|c| c.is_numeric() || matches!(c, '$' | '€' | '£' | '₪' | '¥' | '₽' | '₹'));
    has(what, MESSAGE, MESSAGE_STEMS) && !is_strict(what) && !sum && !has(what, MONEY, &[])
}

fn has(name: &str, words: &[&str], stems: &[&str]) -> bool {
    // ש״ח is one word, however its mark is typed.
    name.to_lowercase()
        .replace(['״', '׳', '"', '\''], "")
        .split(|c: char| !c.is_alphanumeric())
        // "משלוח" is a delivery: it only looks like sending.
        .filter(|word| !word.contains("משלוח"))
        .any(|word| words.contains(&word) || stems.iter().any(|stem| word.contains(stem)))
}

/// Money or a deletion: never goes by itself when a countdown ends.
pub fn is_strict(name: &str) -> bool {
    has(name, STRICT, STRICT_STEMS)
}

/// Whether this is the kind of button that can't be taken back.
pub fn is_final(name: &str) -> bool {
    is_strict(name) || has(name, SENDS, SENDS_STEMS)
}

/// Whether a press on this thing can't be taken back. Only things that do something
/// when pressed count: a tab, a chat or a line of text may have "payment" in its name
/// and still only be a place to go. Roles come both as macOS and agent-desktop name them.
pub fn does_something_final(role: &str, name: &str) -> bool {
    let role = role.to_lowercase();
    let role = role.trim_start_matches("ax");
    if !matches!(role, "button" | "link" | "menuitem" | "menubutton" | "popupbutton" | "checkbox" | "switch") || !is_final(name) {
        return false;
    }
    // A long name is usually a row that happens to be a button ("Dana: did you pay?").
    // A button that says what it does says so at its start.
    let words: Vec<&str> = name.split_whitespace().collect();
    words.len() <= 6 || is_final(&words[..2].join(" "))
}

/// The same for what's at a point on screen, which may be the words or the icon inside a
/// button. Says the button's name.
pub fn element_is_final(there: &recorder::Element) -> Option<String> {
    if does_something_final(&there.role, &there.label) {
        return Some(clean(&there.label));
    }
    there.around.iter().find(|(role, name)| does_something_final(role, name)).map(|(_, name)| clean(name))
}

/// The buttons that close, minimise or zoom a window.
pub fn is_window_button(there: &recorder::Element) -> bool {
    matches!(there.subrole.as_str(), "AXCloseButton" | "AXMinimizeButton" | "AXZoomButton" | "AXFullScreenButton")
}

/// Pages about who gets in, what they may do and who pays. George doesn't go on in one
/// without the user saying so, however it got there.
pub fn is_guarded(address: &str) -> bool {
    const HOSTS: &[&str] = &["accounts.google.com", "myaccount.google.com", "pay.google.com", "appleid.apple.com", "account.apple.com"];
    const PARTS: &[&str] = &[
        "twofactor", "two-factor", "two_factor", "2fa", "mfa", "reauth", "checkpoint", "system_users", "security", "billing", "payment_method",
        "payment-method", "oauth", "api-keys", "api_keys", "access_token", "password",
    ];
    let bare = address.to_lowercase();
    let bare = bare.split(['?', '#']).next().unwrap_or_default();
    let Some((_, rest)) = bare.split_once("://") else { return false };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    // Opening an account shows nobody's details: the form is empty.
    if path.split('/').any(|part| matches!(part, "signup" | "sign-up" | "register" | "join")) {
        return false;
    }
    HOSTS.contains(&host) || path.split('/').any(|part| PARTS.iter().any(|p| part.contains(p)))
}

/// Bring up an open browser tab by words in its title. Says which it was.
pub fn switch_tab(words: &str) -> Result<String, String> {
    const BROWSERS: &[&str] = &["Google Chrome", "Safari", "Arc", "Brave Browser", "Microsoft Edge", "Firefox"];
    let wanted: Vec<String> = clean(words).to_lowercase().split_whitespace().map(str::to_string).collect();
    if wanted.is_empty() {
        return Err("no words to look for".into());
    }
    let (mut fits, mut open) = (Vec::new(), Vec::new());
    for browser in BROWSERS {
        let Ok(window) = window_of(browser) else { continue };
        for thing in things_in(&window).into_iter().filter(|t| matches!(t.role.as_str(), "radiobutton" | "tab")) {
            let name = thing.name.to_lowercase();
            if wanted.iter().all(|w| name.contains(w.as_str())) {
                fits.push((*browser, thing.clone()));
            }
            open.push(thing.name);
        }
    }
    // Of several, one called exactly that is the one meant: "Wikipedia", not "Eiffel Tower - Wikipedia".
    let exactly = |name: &str| clean(name).to_lowercase().split_whitespace().collect::<Vec<_>>() == wanted.iter().map(String::as_str).collect::<Vec<_>>();
    if fits.len() > 1 && fits.iter().filter(|(_, t)| exactly(&t.name)).count() == 1 {
        fits.retain(|(_, t)| exactly(&t.name));
    }
    match fits.as_slice() {
        [(browser, tab)] => {
            desk(&["click", &tab.handle])?;
            bring_up(browser)?;
            Ok(tab.name.clone())
        }
        [] => Err(format!("no open tab has \"{words}\" in its title. Open tabs: {}", open.iter().take(25).map(|t| t.chars().take(40).collect::<String>()).collect::<Vec<_>>().join(" / "))),
        many => Err(format!("several tabs fit \"{words}\": {}", many.iter().take(8).map(|(_, t)| t.name.as_str()).collect::<Vec<_>>().join(" / "))),
    }
}

/// Programs where typing is running commands.
pub fn is_terminal(bundle: &str) -> bool {
    const TERMINALS: &[&str] = &["windowsterminal.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "conhost.exe", "openconsole.exe", "wezterm", "alacritty.exe", "mintty.exe", "warp.exe", "com.apple.terminal", "com.googlecode.iterm2", "dev.warp", "com.mitchellh.ghostty", "net.kovidgoyal.kitty", "org.alacritty", "io.alacritty", "co.zeit.hyper", "com.github.wez.wezterm"];
    TERMINALS.iter().any(|t| bundle.starts_with(t))
}

/// What pressing this would do that can't be taken back, in a few words; None if it's
/// harmless. Return is the hard one: it searches, and it sends, and it pays. It's let
/// through only where it's known to be the first.
pub fn key_is_final(app: &str, focus: &local::Focus, combo: &str) -> Option<String> {
    const MESSAGING: &[&str] = &["whatsapp", "com.apple.mobilesms", "telegram", "tinyspeck", "discord", "signal", "messenger", "microsoft.teams", "microsoft.outlook", "teams.exe", "outlook.exe", "olk.exe", "slack.exe", "hxoutlook", "com.apple.mail", "readdle.smartemail", "superhuman"];
    const CALM: &[&str] = &["explorer.exe", "calculatorapp.exe", "notepad.exe", "systemsettings.exe", "spotify.exe", "photos.exe", "searchhost.exe", "com.apple.finder", "com.apple.calculator", "com.apple.systempreferences", "com.spotify", "com.apple.music", "com.apple.maps", "com.apple.dictionary", "com.apple.preview"];
    const LOOKING: &[&str] = &["search", "address", "url", "find", "filter", "location", "חיפוש", "חפש", "כתובת", "סינון", "recherche", "adresse", "suche", "buscar", "cerca", "zoeken", "поиск", "بحث", "搜索", "検索"];
    const RETURN: u16 = 36;
    const KEYPAD_ENTER: u16 = 76;
    const SPACE: u16 = 49;
    const DELETE: u16 = 51;
    const D: u16 = 2;
    const S: u16 = 1;
    const FORWARD_DELETE: u16 = 117;
    const CMD: u64 = 0x10_0000;
    const ALT: u64 = 0x8_0000;
    const SHIFT: u64 = 0x2_0000;
    let (flags, key) = local::parse_combo(combo)?;
    let messaging = MESSAGING.iter().any(|m| focus.bundle.contains(m));
    let names = focus.names.to_lowercase();
    if does_something_final(&focus.role, &focus.names) && matches!(key, RETURN | KEYPAD_ENTER | SPACE) {
        return Some(format!("Press “{}” in {app}", clean(&focus.names)));
    }
    if messaging && key == D && flags == CMD | SHIFT {
        return Some(format!("Send in {app}"));
    }
    // Outlook's own key for it, on a PC.
    if cfg!(windows) && messaging && key == S && flags == ALT {
        return Some(format!("Send in {app}"));
    }
    // Past the Recycle Bin, on Windows.
    if cfg!(windows) && key == FORWARD_DELETE && flags & SHIFT != 0 {
        return Some(format!("Delete for good, in {app}"));
    }
    if key == DELETE && flags == CMD | SHIFT {
        return Some(format!("Empty the Trash or delete, in {app}"));
    }
    if !matches!(key, RETURN | KEYPAD_ENTER) || is_terminal(&focus.bundle) || CALM.iter().any(|c| focus.bundle.starts_with(c)) {
        return None;
    }
    // "Message #research" isn't a search field: whole words only.
    let words: Vec<&str> = names.split(|c: char| !c.is_alphanumeric()).collect();
    let looking = LOOKING.iter().any(|l| words.contains(l)) && !["message", "reply", "comment", "הודעה", "תגובה"].iter().any(|m| words.contains(m));
    let in_text = focus.role.is_empty() || focus.role.contains("Text") || focus.role == "AXComboBox" || focus.role == "AXWebArea" || focus.role == "AXGroup";
    if looking && !messaging || !in_text {
        return None;
    }
    Some(if messaging { format!("Send in {app}") } else { format!("Press Return in {app}") })
}

/// Have the user agree in George's bar. Without George to ask them, the answer is no.
fn agreed(what: &str) -> Result<(), String> {
    match confirm::put(&json!({ "confirm": what, "strict": !is_just_a_message(what) })) {
        Some(answer) if answer["yes"].as_bool().unwrap_or(false) => Ok(()),
        Some(_) => Err(format!("the user said no to \"{what}\". Don't try it another way.")),
        None => Err(format!("\"{what}\" can't be taken back, and George couldn't ask the user. Leave it to them.")),
    }
}

/// What the bar asks before George goes on in a guarded page, in the user's language.
pub fn page_question(host: &str, hebrew: bool) -> String {
    if hebrew {
        format!("הגעתי לדף של אבטחה, הרשאות או תשלום: {host}. להמשיך בו?")
    } else {
        format!("This is a page about security, access or payment: {host}. Go on in it?")
    }
}

fn agreed_to_page(host: &str) -> Result<(), String> {
    match confirm::put(&json!({ "confirm": page_question(host, crate::detect::system_language() == "he"), "strict": true })) {
        Some(answer) if answer["yes"].as_bool().unwrap_or(false) => Ok(()),
        _ => Err("the user didn't agree to go on there. Stop and tell them.".into()),
    }
}

/// Whether the app has the keyboard. Asked afresh each time: what AppKit tells a
/// program with no event loop is whatever was true when it started.
fn has_keyboard(app: &str) -> bool {
    desk(&["list-windows", "--app", app])
        .is_ok_and(|all| all.as_array().is_some_and(|w| w.iter().any(|w| w["is_focused"].as_bool().unwrap_or(false))))
}

fn bring_up(app: &str) -> Result<(), String> {
    if has_keyboard(app) {
        return Ok(());
    }
    local::bring_up(app);
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(3) {
        if has_keyboard(app) {
            std::thread::sleep(Duration::from_millis(120));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Err(format!("couldn't bring {app} to the front"))
}

/// The app's window and what was last seen in it.
#[derive(Clone)]
struct Seen {
    window: Window,
    things: Vec<Thing>,
}

fn look(app: &str) -> Result<Seen, String> {
    let window = window_of(app)?;
    let things = things_in(&window);
    Ok(Seen { window, things })
}

/// `seen` is the screen as the step before left it: looking again would cost as much
/// as the click itself.
fn click(app: &str, target: &str, seen: Option<&Seen>) -> Result<String, String> {
    let name = target.trim();
    let began = Instant::now();
    let press = |seen: &Seen| -> Result<Option<String>, String> {
        let Some(thing) = named(&seen.things, name)? else { return Ok(None) };
        if does_something_final(&thing.role, &thing.name) {
            if let Err(no) = agreed(&format!("Press “{}” in {app}", thing.name)) {
                return Ok(Some(format!("REFUSED: {no}")));
            }
            // The yes was for what was on screen then. Is it still?
            let still = look(app).is_ok_and(|now| named(&now.things, name).is_ok_and(|t| t.is_some_and(|t| t.name == thing.name && t.role == thing.role)));
            if !still {
                return Ok(Some("REFUSED: the screen changed while the user was asked. Look again.".into()));
            }
        }
        desk(&["click", &thing.handle])?;
        Ok(Some(format!("clicked \"{}\" by name ({} ms)", thing.name, began.elapsed().as_millis())))
    };
    let finish = |done: String| match done.strip_prefix("REFUSED: ") {
        Some(why) => Err(why.to_string()),
        None => Ok(done),
    };
    match seen.map(press) {
        Some(Ok(Some(done))) => return finish(done),
        Some(Err(e)) if e.ends_with(UNSURE) => return Err(e),
        _ => {}
    }
    // Not there, or not any more: see how things are now.
    let now = look(app)?;
    match press(&now) {
        Ok(Some(done)) => finish(done),
        Ok(None) => Err(format!("nothing is called \"{name}\". With no steps, george-act lists what's there")),
        Err(e) if e.ends_with(UNSURE) => Err(e),
        Err(e) => Err(format!("{e}. Use more of its name")),
    }
}

/// Wait for the window to stop changing after a step, and return what's in it.
/// `patience` is how long nothing at all happening is given before it counts as done;
/// `last` is the step the agent goes by, where a window just opened mustn't be missed.
fn settle(app: &str, before: Option<&Seen>, last: bool) -> Option<Seen> {
    let patience = Duration::from_millis(if last { 450 } else { 120 });
    // Text can go on changing by itself, as a clock does: only controls are waited for.
    let names = |t: &[Thing]| t.iter().filter(|t| !t.is_text()).map(|t| (t.role.clone(), t.name.clone())).collect::<Vec<_>>();
    let was = before.map(|b| names(&b.things)).unwrap_or_default();
    let since = Instant::now();
    let mut latest: Option<Seen> = None;
    loop {
        std::thread::sleep(Duration::from_millis(50));
        let window = match &latest {
            Some(seen) if !last && !seen.things.is_empty() => Ok(seen.window.clone()),
            _ => window_of(app),
        };
        let late = since.elapsed() > Duration::from_secs(3);
        let Ok(window) = window else {
            // Just opened, perhaps: its window is on the way.
            if late {
                return None;
            }
            continue;
        };
        let now = Seen { things: things_in(&window), window };
        let still = latest.as_ref().is_some_and(|l| names(&l.things) == names(&now.things));
        if late || (still && (names(&now.things) != was || since.elapsed() > patience)) {
            return Some(now);
        }
        latest = Some(now);
    }
}

fn list(things: &[&Thing]) -> String {
    let short = |t: &Thing, most: usize| t.name.chars().take(most).collect::<String>();
    let mut out = String::new();
    let mut part = |things: Vec<&&Thing>, most: usize, line: &dyn Fn(&Thing) -> String| {
        for t in things.iter().take(most) {
            out.push_str(&line(t));
        }
        if things.len() > most {
            out.push_str(&format!("  …and {} more\n", things.len() - most));
        }
    };
    part(things.iter().filter(|t| t.is_text()).collect(), 30, &|t| format!("  text \"{}\"\n", short(t, 160)));
    part(things.iter().filter(|t| !t.is_text()).collect(), 60, &|t| format!("  {} \"{}\"\n", t.role, short(t, 80)));
    out
}

fn step(app: &str, line: &str, seen: Option<&Seen>) -> Result<String, String> {
    let (kind, rest) = line.split_once(':').ok_or_else(|| format!("not a step: {line}"))?;
    let rest = rest.trim();
    // Keys go to whoever is in front: make sure that's the app that was meant.
    let front = || bring_up(app);
    match kind.trim() {
        "click" => click(app, rest, seen),
        "open" => local::open_named(rest, if rest.starts_with("https://") { app } else { "" }),
        "type" => front()
            .and_then(|()| {
                if local::typing_is_secret() {
                    Err("that's a password field. Leave it to the user".to_string())
                } else if is_terminal(&local::focus().bundle) {
                    Err("that's a terminal. Run commands with your own shell, where the user's permissions apply".into())
                } else {
                    Ok(())
                }
            })
            .and_then(|()| crate::pointer::desktop::type_text(rest))
            .map(|()| "typed it".into()),
        "key" => front()
            .and_then(|()| {
                let focus = local::focus();
                if is_terminal(&focus.bundle) {
                    return Err("that's a terminal. Run commands with your own shell, where the user's permissions apply".to_string());
                }
                let Some(what) = key_is_final(app, &focus, rest) else { return Ok(()) };
                agreed(&what)?;
                if local::focus() == focus { Ok(()) } else { Err("the screen changed while the user was asked. Look again".into()) }
            })
            .and_then(|()| local::press_combo(rest))
            .map(|()| format!("pressed {rest}")),
        "tab" => switch_tab(rest).map(|title| format!("on the tab \"{title}\"")),
        "wait" => desk(&["wait", "--app", app, "--text", rest, "--timeout", "10000"]).map(|_| format!("\"{rest}\" is on screen")),
        other => Err(format!("no step called {other}")),
    }
}

/// `george act …`. Returns the exit code.
pub fn main(args: Vec<String>) -> i32 {
    let (mut app, mut steps) = (String::new(), Vec::new());
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--app" => app = args.next().unwrap_or_default(),
            "--confirm" => {
                let yes = agreed(&args.next().unwrap_or_default());
                println!("{}", yes.as_ref().map_or_else(|no| no.clone(), |()| "The user said yes.".to_string()));
                return yes.is_err() as i32;
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return 0;
            }
            _ => steps.push(arg),
        }
    }
    if app.is_empty() {
        eprintln!("{HELP}");
        return 2;
    }
    // George's own windows hold its questions to the user. They aren't an agent's to answer.
    if app.trim().eq_ignore_ascii_case("george") {
        println!("George's own windows are off limits.");
        return 1;
    }
    if steps.is_empty() {
        return match look(&app) {
            Ok(seen) => {
                print!("Window \"{}\"\n{}", seen.window.title, list(&seen.things.iter().collect::<Vec<_>>()));
                0
            }
            Err(e) => {
                println!("{e}");
                1
            }
        };
    }
    let first = look(&app).ok();
    let mut latest = first.clone();
    let mut code = 0;
    let since = now_ms();
    let mut allowed: Vec<String> = Vec::new();
    for (i, line) in steps.iter().enumerate() {
        // The user's hand comes first: wait for it, and don't carry on blind after it.
        if let Some(user) = confirm::put(&json!({ "quiet_since": since })) {
            if user["stopped"].as_bool().unwrap_or(false) {
                println!("{}. The user stopped this. Do nothing more.", i + 1);
                return 1;
            }
            if i > 0 && user["touched"].as_bool().unwrap_or(false) || !user["quiet"].as_bool().unwrap_or(true) {
                println!("{}. NOT DONE: the user is using the mouse or keyboard themselves. Look at the screen again before going on.", i + 1);
                code = 1;
                break;
            }
        }
        // Wherever the last step led: not on in a security or billing page unasked.
        let page = latest.as_ref().map(|_| local::front_address()).unwrap_or_default();
        let host = page.split('/').nth(2).unwrap_or_default().to_string();
        if !line.trim_start().starts_with("open") && !line.trim_start().starts_with("tab") && is_guarded(&page) && !allowed.contains(&host) {
            if let Err(no) = agreed_to_page(&host) {
                println!("{}. NOT DONE: this is a security or billing page ({host}), and {no}", i + 1);
                code = 1;
                break;
            }
            allowed.push(host);
        }
        let began = Instant::now();
        let outcome = step(&app, line, latest.as_ref());
        crate::note(&format!("act: {} {}", line.split(':').next().unwrap_or_default(), match &outcome {
            Ok(_) => format!("ok {} ms", began.elapsed().as_millis()),
            Err(_) => format!("failed {} ms", began.elapsed().as_millis()),
        }));
        match outcome {
            Ok(done) => println!("{}. {done}", i + 1),
            Err(e) => {
                println!("{}. FAILED: {e}", i + 1);
                code = 1;
            }
        }
        latest = settle(&app, latest.as_ref(), code != 0 || i + 1 == steps.len());
        if code != 0 {
            break;
        }
    }
    let title = latest.as_ref().map(|s| s.window.title.clone()).unwrap_or_default();
    let first = first.map(|s| s.things).unwrap_or_default();
    let latest = latest.map(|s| s.things).unwrap_or_default();
    let within = |t: &Thing, all: &[Thing]| all.iter().any(|o| o.role == t.role && o.name == t.name);
    let appeared: Vec<&Thing> = latest.iter().filter(|t| !within(t, &first)).collect();
    let gone = first.iter().filter(|t| !within(t, &latest)).count();
    println!("Window \"{title}\"");
    if appeared.is_empty() && gone == 0 {
        println!("Nothing with a name changed on screen.");
    } else {
        print!("New on screen:\n{}", list(&appeared));
        println!("{gone} things went away.");
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_that_cannot_be_taken_back_are_recognised() {
        for name in ["Send", "Send message", "Pay now", "Delete…", "שלח", "לשלוח", "שליחה", "מחיקה", "אישור", "Buy $5"] {
            assert!(is_final(name), "{name}");
        }
        for name in ["Share", "Postpone", "Search", "כאשר", "דמי משלוח", "New Chat", "Display", "הגדרות"] {
            assert!(!is_final(name), "{name}");
        }
        // A message may go when its countdown ends; nothing else does, however it's worded.
        for what in ["Press “Send” in WhatsApp", "Send in Messages", "לשלוח לדנה: אני בדרך", "Reply to Tom: see you"] {
            assert!(is_just_a_message(what), "{what}");
        }
        for what in ["Payment of $200 to Dana", "Send $200 to Dana", "לשלוח 200 שקל לדנה", "Empty Trash", "Place order", "Submit", "Publish the post", "Bezahlen", "go ahead?", "", "לשלוח לדנה 200 ש״ח", "Send 500 to Dana", "Send all 0.5 BTC", "Send the rent money"] {
            assert!(!is_just_a_message(what), "{what}");
        }
        assert!(is_strict("Pay now") && is_strict("מחק לצמיתות") && is_strict("Transfer $5"));
        assert!(!is_strict("Send") && !is_strict("שלח הודעה"));
    }

    #[test]
    fn places_with_payment_in_their_name_are_not_payments() {
        // Once, a tab was taken for a payment.
        assert!(!does_something_final("AXRadioButton", "Payment settings | Meta Business Suite"));
        assert!(!does_something_final("AXRow", "Pay rent"));
        assert!(!does_something_final("button", "Dana: did you send the payment for the hotel we talked about"));
        assert!(does_something_final("AXButton", "Pay now") && does_something_final("link", "שלח") && does_something_final("menuitem", "Delete…"));
        let inside = recorder::Element { role: "AXStaticText".into(), label: "→".into(), around: vec![("AXButton".into(), "Send".into())], ..Default::default() };
        assert_eq!(element_is_final(&inside).as_deref(), Some("Send"));
        // The words inside a link carry the link's own name.
        let words = recorder::Element { role: "AXStaticText".into(), label: "Pay now".into(), around: vec![("AXLink".into(), "Pay now".into())], ..Default::default() };
        assert_eq!(element_is_final(&words).as_deref(), Some("Pay now"));
        assert!(does_something_final("AXButton", "Pay $49.00 to Acme with your saved card"));
    }

    #[test]
    fn return_is_let_through_only_where_it_searches() {
        let focus = |bundle: &str, role: &str, names: &str| local::Focus { bundle: bundle.into(), role: role.into(), names: names.into() };
        let asks = |f: &local::Focus, combo: &str| key_is_final("App", f, combo).is_some();
        let chrome = "com.google.chrome";
        for combo in ["return", "cmd+return", "command + enter", "ctrl+return"] {
            assert!(asks(&focus(chrome, "AXTextArea", "Type a message"), combo), "{combo}");
            assert!(asks(&focus("com.tinyspeck.slackmacgap", "AXTextArea", "Message to #research"), combo), "{combo}");
        }
        assert!(asks(&focus("com.apple.mobilesms", "AXTextField", ""), "return"));
        #[cfg(target_os = "macos")]
        assert!(asks(&focus("com.apple.mail", "AXWebArea", ""), "cmd+shift+d"));
        #[cfg(windows)]
        assert!(asks(&focus("explorer.exe", "AXRow", "Report.docx"), "shift+del"));
        assert!(asks(&focus(chrome, "AXButton", "Pay now"), "space"));
        #[cfg(target_os = "macos")]
        assert!(asks(&focus("com.apple.finder", "AXOutline", ""), "cmd+shift+delete"));
        assert!(asks(&focus(chrome, "AXTextField", "Message Search team"), "return"));
        for (bundle, role, names) in [(chrome, "AXTextField", "Address and search bar"), (chrome, "AXComboBox", "Search"), (chrome, "AXTextField", "חיפוש"), ("com.apple.calculator", "AXGroup", "")] {
            assert!(!asks(&focus(bundle, role, names), "return"), "{names}");
        }
        assert!(!asks(&focus(chrome, "AXTextArea", "Type a message"), "space"));
        assert!(!asks(&focus(chrome, "AXTextArea", "Type a message"), "cmd+a"));
    }

    #[test]
    fn security_and_billing_pages_are_guarded() {
        for page in ["https://business.facebook.com/security/twofactor/reauth/?x=1", "https://business.facebook.com/latest/settings/system_users", "https://accounts.google.com/v3/signin", "https://github.com/settings/billing"] {
            assert!(is_guarded(page), "{page}");
        }
        for page in ["https://www.youtube.com/watch?v=security", "https://example.com/wp-admin/post.php?post=17", "https://accounts.google.com/signup/name?flowEntry=SignUp", "https://accounts.google.com/lifecycle/steps/signup/name", "https://app.example.com/dashboard", "", "https://mail.google.com/mail/u/0/#inbox"] {
            assert!(!is_guarded(page), "{page}");
        }
    }

    #[test]
    fn a_name_means_one_thing_or_nothing() {
        let thing = |name: &str, usable| Thing { role: "button".into(), name: name.into(), handle: name.into(), usable };
        let all = [thing("Share", true), thing("Share media", true), thing("Back", true), thing("Back", true), thing("Next", false)];
        assert_eq!(named(&all, "share").unwrap().unwrap().name, "Share");
        assert_eq!(named(&all, "media").unwrap().unwrap().name, "Share media");
        assert!(named(&all, "back").is_err());
        let menu = Thing { role: "menuitem".into(), ..thing("File", true) };
        assert_eq!(named(&[menu, thing("File", true)], "file").unwrap().unwrap().role, "menuitem");
        assert!(named(&all, "next").unwrap().is_none());
        assert!(named(&all, "nothing").unwrap().is_none());
    }
}

//! "About to send. Go ahead?" Asked in the bar, with a countdown, right before a step
//! that can't be taken back. A plain message goes when the time is up unless it's cancelled;
//! everything else goes only if the user says so: with the button, with Return, or by saying
//! that they approve. Anything else they say is neither: the step is put off, and their words
//! go to whoever asked, to be done first. `george-act` asks
//! through a socket, so saying "the user agreed" isn't enough. It's a guard against
//! mistakes, not a wall: an agent allowed to run any command can press buttons without it.

use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut};

use crate::{detect::data_dir, guard, now_ms};

/// How long a message waits before it goes, and how long a payment waits for a press.
const SENDING_MS: u64 = 6_000;
const STRICT_MS: u64 = 30_000;

static NEXT: AtomicU64 = AtomicU64::new(1);
/// One question at a time; the rest wait their turn.
static TURN: Mutex<()> = Mutex::new(());
static WAITING: Mutex<Option<(u64, Sender<Answer>)>> = Mutex::new(None);
/// When everything was last told to stop: no question asked before that gets a yes.
static CANCELLED: AtomicU64 = AtomicU64::new(0);
/// The question the bar has on screen, and when the clock was last held because the user
/// has begun to say something; 0 while it isn't.
static SHOWN: AtomicU64 = AtomicU64::new(0);
static HELD: AtomicU64 = AtomicU64::new(0);
/// The same for what's being written in George's own window: when it last changed.
static WRITTEN: AtomicU64 = AtomicU64::new(0);
/// There's something written there with the caret in it: Return sends that, and says nothing
/// about the question, however long ago the last letter was.
static DRAFT: AtomicBool = AtomicBool::new(false);
/// A question nobody can see isn't answered by silence.
const SHOW_WITHIN_MS: u64 = 4_000;
/// A press this soon was meant for whatever was there before.
const TOO_SOON_MS: u64 = 450;
/// How long the clock is held for someone who has begun to speak, each time they do.
const HOLD_MS: u64 = 20_000;
/// The least that's left on it when that turns out not to have been for George.
const LEFT_MS: u64 = 3_000;

/// What the user answered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Yes,
    No,
    /// Neither. They said what to change or add first, and whoever asked is given those words.
    More,
}

/// The time there is to answer. While the user is speaking it stands still, and running out
/// then is never a yes: only their words are.
struct Clock {
    end: u64,
    strict: bool,
    /// What was left when it was stopped.
    held: Option<u64>,
}

impl Clock {
    fn hold(&mut self, now: u64) {
        self.held = self.held.or(Some(self.end.saturating_sub(now)));
        self.end = self.end.max(now + HOLD_MS);
    }

    fn release(&mut self, now: u64) {
        if let Some(left) = self.held.take() {
            self.end = now + left.max(LEFT_MS);
        }
    }

    fn over(&self, now: u64) -> Option<Answer> {
        (now >= self.end).then_some(if self.strict || self.held.is_some() { Answer::No } else { Answer::Yes })
    }
}

/// Return says yes while a question is up, whichever app is in front, and goes no further
/// than George. It's taken only once the question has been there to read, and never from
/// someone in the middle of typing: their Return is meant for what they're writing.
struct Enter<'a> {
    app: &'a AppHandle,
    id: u64,
    on: bool,
}
const READ_MS: u64 = 800;
const TYPING_MS: u64 = 1_200;

/// The one by the numbers is a key of its own on a Mac. To Windows both are the same.
fn enter_keys() -> Vec<Shortcut> {
    let keys: &[Code] = if cfg!(windows) { &[Code::Enter] } else { &[Code::Enter, Code::NumpadEnter] };
    keys.iter().map(|key| Shortcut::new(None, *key)).collect()
}

/// Whether a shortcut that was pressed is this one.
pub fn is_enter(shortcut: &Shortcut) -> bool {
    enter_keys().contains(shortcut)
}

/// Return was pressed while it was George's.
pub fn entered() {
    if let Ok(waiting) = WAITING.lock() {
        if let Some((_, tell)) = waiting.as_ref() {
            let _ = tell.send(Answer::Yes);
        }
    }
}

impl Enter<'_> {
    fn take(&mut self, wanted: bool) {
        if wanted == self.on {
            return;
        }
        let shortcuts = self.app.global_shortcut();
        for key in enter_keys() {
            let done = if wanted { shortcuts.register(key) } else { shortcuts.unregister(key) };
            if let Err(e) = done {
                crate::note(&format!("confirm: return key: {e}"));
            }
        }
        self.on = wanted;
        let _ = self.app.emit("confirm:enter", json!({ "id": self.id, "on": wanted }));
    }
}

/// Let go before anything else is done: the step itself may be a press of Return.
impl Drop for Enter<'_> {
    fn drop(&mut self) {
        self.take(false);
        guard::while_asking(false);
    }
}

/// George was told to stop: whatever is being asked, the answer is no.
pub fn cancel() {
    CANCELLED.store(now_ms(), SeqCst);
}

/// Ask, and wait for the answer. `what` is a few words on what is about to happen.
pub fn ask(app: &AppHandle, what: &str, strict: bool) -> Answer {
    // Taken before waiting for a turn: a stop in the meantime counts too.
    let began = now_ms();
    let called_off = || CANCELLED.load(SeqCst) >= began || guard::stopped_since(began);
    let Ok(_turn) = TURN.lock() else { return Answer::No };
    if called_off() {
        return Answer::No;
    }
    let (tell, told) = channel();
    let id = NEXT.fetch_add(1, SeqCst);
    let ms = if strict { STRICT_MS } else { SENDING_MS };
    if let Ok(mut waiting) = WAITING.lock() {
        *waiting = Some((id, tell));
    }
    HELD.store(0, SeqCst);
    WRITTEN.store(0, SeqCst);
    guard::expect_hand(ms + 700);
    let asked = now_ms();
    let _ = app.emit("confirm:ask", json!({ "id": id, "what": what, "strict": strict, "until": asked + ms }));
    let on_phone = crate::phone::relay_confirm(id, what, strict, ms);
    let mut clock = Clock { end: asked + ms, strict, held: None };
    let mut heard = 0;
    guard::while_asking(true);
    let mut enter = Enter { app, id, on: false };
    let mut seen = None;
    let answer = loop {
        let now = now_ms();
        if SHOWN.load(SeqCst) == id {
            let seen = *seen.get_or_insert(now);
            enter.take(now > seen + READ_MS && !DRAFT.load(SeqCst) && !guard::typed_since(now.saturating_sub(TYPING_MS)));
        }
        if called_off() || (!on_phone && SHOWN.load(SeqCst) != id && now > asked + SHOW_WITHIN_MS) {
            break Answer::No;
        }
        // Answering aloud takes longer than the clock allows. Once they've begun to
        // speak, only their words say yes; if it was nothing, the clock goes on.
        let hold = HELD.load(SeqCst).max(WRITTEN.load(SeqCst));
        if hold != heard {
            heard = hold;
            if hold > 0 {
                clock.hold(now);
                guard::expect_hand(clock.end - now + 700);
            } else {
                clock.release(now);
            }
            let _ = app.emit("confirm:held", json!({ "id": id, "on": hold > 0, "until": clock.end }));
        }
        if let Some(answer) = clock.over(now) {
            break answer;
        }
        if let Ok(answer) = told.recv_timeout(Duration::from_millis(60)) {
            if answer != Answer::Yes || now_ms() > asked + TOO_SOON_MS {
                break answer;
            }
        }
    };
    drop(enter);
    if let Ok(mut waiting) = WAITING.lock() {
        *waiting = None;
    }
    // Their hand may still be leaving the button.
    guard::expect_hand(700);
    let _ = app.emit("confirm:over", json!({ "id": id }));
    let word = match answer {
        Answer::Yes => "yes",
        Answer::No => "no",
        Answer::More => "more to do first",
    };
    crate::note(&format!("confirm: strict={strict} {word} after {} ms", now_ms() - asked));
    // Stopped in the very last moment is still stopped.
    if called_off() { Answer::No } else { answer }
}

/// `more`: neither yes nor no. What they said instead has been handed on by now.
#[tauri::command]
pub fn confirm_answer(id: u64, yes: bool, more: Option<bool>) {
    if let Ok(waiting) = WAITING.lock() {
        if let Some((asked, tell)) = waiting.as_ref() {
            if *asked == id {
                let _ = tell.send(match (yes, more) {
                    (true, _) => Answer::Yes,
                    (_, Some(true)) => Answer::More,
                    _ => Answer::No,
                });
            }
        }
    }
}

/// The bar has the question on screen.
#[tauri::command]
pub fn confirm_shown(id: u64) {
    SHOWN.store(id, SeqCst);
}

/// The user has begun to say something.
#[tauri::command]
pub fn confirm_hold() {
    HELD.store(now_ms(), SeqCst);
}

/// It was nothing, or not for George: the clock goes on from where it was.
#[tauri::command]
pub fn confirm_release() {
    HELD.store(0, SeqCst);
}

/// What's in the box in George's own window. `draft`: something is, with the caret in it.
/// `changed`: it was just written in, or with false, emptied.
#[tauri::command]
pub fn confirm_writing(draft: bool, changed: Option<bool>) {
    DRAFT.store(draft, SeqCst);
    match changed {
        Some(true) => WRITTEN.store(now_ms(), SeqCst),
        Some(false) => WRITTEN.store(0, SeqCst),
        None => {}
    }
}

fn address() -> PathBuf {
    data_dir().join(if cfg!(unix) { "george.sock" } else { "george.port" })
}

#[cfg(unix)]
type Line = UnixStream;
/// Windows has no sockets in the file system that Rust knows of. A port on this computer
/// does, with a password in a file only the user can read.
#[cfg(windows)]
type Line = std::net::TcpStream;

#[cfg(unix)]
fn listen() -> std::io::Result<impl FnMut() -> Option<Line>> {
    let _ = std::fs::remove_file(address());
    let listener = UnixListener::bind(address())?;
    let _ = crate::sys::set_mode(&address(), 0o600);
    Ok(move || listener.accept().ok().map(|(line, _)| line))
}

#[cfg(windows)]
fn listen() -> std::io::Result<impl FnMut() -> Option<Line>> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let mut secret = [0u8; 24];
    getrandom::fill(&mut secret).map_err(|e| std::io::Error::other(e.to_string()))?;
    let secret: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::write(address(), format!("{} {secret}", listener.local_addr()?.port()))?;
    Ok(move || {
        let (mut line, _) = listener.accept().ok()?;
        // The password comes first. Whoever hasn't got it isn't waited for.
        let mut said = vec![0u8; secret.len()];
        line.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        std::io::Read::read_exact(&mut line, &mut said).ok()?;
        (said == secret.as_bytes()).then_some(line)
    })
}

#[cfg(unix)]
fn reach() -> Option<Line> {
    UnixStream::connect(address()).ok()
}

#[cfg(windows)]
fn reach() -> Option<Line> {
    let said = std::fs::read_to_string(address()).ok()?;
    let (port, secret) = said.split_once(' ')?;
    let mut line = std::net::TcpStream::connect(("127.0.0.1", port.parse().ok()?)).ok()?;
    line.write_all(secret.as_bytes()).ok()?;
    Some(line)
}

/// Answer `george-act`: {"confirm": what, "strict": bool} or {"quiet_since": ms}.
pub fn serve(app: AppHandle) {
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(data_dir());
        let mut next = match listen() {
            Ok(next) => next,
            Err(e) => return crate::note(&format!("confirm socket: {e}")),
        };
        loop {
            let Some(stream) = next() else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            let app = app.clone();
            std::thread::spawn(move || {
                let mut line = String::new();
                let Ok(half) = stream.try_clone() else { return };
                if BufReader::new(half).read_line(&mut line).is_err() {
                    return;
                }
                let Ok(question) = serde_json::from_str::<Value>(&line) else { return };
                let answer = if let Some(what) = question["confirm"].as_str() {
                    let answer = ask(&app, what, question["strict"].as_bool().unwrap_or(true));
                    json!({ "yes": answer == Answer::Yes, "more": answer == Answer::More })
                } else {
                    let since = question["quiet_since"].as_u64().unwrap_or(u64::MAX);
                    json!({ "quiet": guard::wait_for_quiet(Duration::from_secs(20)), "touched": guard::touched_since(since), "stopped": guard::stopped_since(since) })
                };
                let mut stream = stream;
                let _ = stream.write_all(format!("{answer}\n").as_bytes());
            });
        }
    });
}

/// Put a question to the running George, from `george-act`. None if it can't be reached.
pub fn put(question: &Value) -> Option<Value> {
    let mut stream = reach()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(STRICT_MS * 3)));
    stream.write_all(format!("{question}\n").as_bytes()).ok()?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).ok()?;
    serde_json::from_str(&line).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_when_time_is_up_and_a_payment_never_does() {
        let (message, payment) = (Clock { end: 6_000, strict: false, held: None }, Clock { end: 30_000, strict: true, held: None });
        assert_eq!((message.over(5_999), message.over(6_000)), (None, Some(Answer::Yes)));
        assert_eq!(payment.over(30_000), Some(Answer::No));
    }

    #[test]
    fn nothing_goes_while_the_user_is_speaking() {
        let mut clock = Clock { end: 6_000, strict: false, held: None };
        clock.hold(5_000);
        assert_eq!(clock.over(6_000), None);
        // Said in two breaths: held from the second.
        clock.hold(12_000);
        assert_eq!((clock.over(31_999), clock.over(32_000)), (None, Some(Answer::No)));
    }

    #[test]
    fn a_noise_only_puts_it_off() {
        let mut clock = Clock { end: 6_000, strict: false, held: None };
        clock.hold(1_000);
        clock.release(1_500);
        assert_eq!((clock.over(6_499), clock.over(6_500)), (None, Some(Answer::Yes)));
        // Near the end there's still time to say no.
        clock.hold(6_400);
        clock.release(6_450);
        assert_eq!((clock.over(9_449), clock.over(9_450)), (None, Some(Answer::Yes)));
        // Let go twice, it's no longer than it was.
        clock.release(9_000);
        assert_eq!(clock.over(9_450), Some(Answer::Yes));
    }
}

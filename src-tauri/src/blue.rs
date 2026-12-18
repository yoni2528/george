//! BlueTTS, natural voices that run on the user's own computer: fetching it, and having it
//! speak. It's Python, so it comes with a Python of its own, all in one folder of George's
//! that goes when it's removed. https://github.com/maxmelichov/BlueTTS, MIT.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::ipc::Channel;

use crate::{recorder::george_home, sys};

/// The voices that come with it. Each speaks Hebrew, English, Spanish, Italian and German.
pub const VOICES: &[&str] = &["noa", "lily", "adam", "daniel"];
const WORKER: &str = include_str!("blue_worker.py");
/// Exactly these versions, whatever is newest: they're what this was tried with.
const CODE: &str = "712f7c9491ad7875fc985e24e166afe43ae649b0";
/// Changed when what's installed changes, so that an older one is put right.
const RELEASE: &str = "1";

/// Something to fetch: from where, its SHA-256, its size, and its name here.
struct Piece {
    url: &'static str,
    sha: &'static str,
    bytes: u64,
    to: &'static str,
}

macro_rules! uv {
    ($file:literal) => {
        concat!("https://github.com/astral-sh/uv/releases/download/0.13.17/", $file)
    };
}
macro_rules! speech {
    ($file:literal) => {
        concat!("https://huggingface.co/notmax123/BlueTTS2.5-onnx/resolve/ef8ee500297ae76467b3ccdef9bcf0b9473df677/", $file)
    };
}

/// What sets Python up. The ordinary PC's on Windows for ARM as well, which runs it: not all
/// of the parts exist for ARM.
#[cfg(windows)]
const UV: Piece = Piece { url: uv!("uv-x86_64-pc-windows-msvc.zip"), sha: "36f0b1614657755db8782842a627bc56f293a6275cfc5d14fa2d62b215646a55", bytes: 16_144_625, to: "uv.zip" };
#[cfg(not(windows))]
const UV: Piece = Piece { url: uv!("uv-aarch64-apple-darwin.tar.gz"), sha: "12d7e5283a4107716389940d8b7b9eff3e5e8152edf3cf51b26d3a7b6736b4ab", bytes: 15_030_232, to: "uv.tar.gz" };

const MODELS: &[Piece] = &[
    Piece { url: speech!("text_encoder.onnx"), sha: "f971aa25315b93efff1850b39fe293aa93ae85df69fabf5e5022318cc632973c", bytes: 27_419_694, to: "text_encoder.onnx" },
    Piece { url: speech!("vector_estimator.onnx"), sha: "50557b34acfafa4b34f21dae263faa74d3f3169f114ff927599a1eff110d0b6e", bytes: 132_475_789, to: "vector_estimator.onnx" },
    Piece { url: speech!("vocoder.onnx"), sha: "b0709df316ff44cc263c04fbf9d17371b16897071a48b79d3634d5f379fb3067", bytes: 101_411_919, to: "vocoder.onnx" },
    Piece { url: speech!("duration_predictor_style.onnx"), sha: "3d0347cfc09234b78a20d5fa50b5c402d338fb99825f40ada8c70301edbb60ea", bytes: 1_508_749, to: "duration_predictor_style.onnx" },
    Piece { url: speech!("tts.json"), sha: "8d80c030dcb9650b722b00bb616a7a81f7d9602f1f5d3c62d9f6e4ec0305e4ea", bytes: 8_959, to: "tts.json" },
    Piece { url: speech!("vocab.json"), sha: "13fba5e735222fcf30d9c062d898982a1ba86d481f11560fbbdf6e0af79417b3", bytes: 3_157, to: "vocab.json" },
    Piece { url: speech!("stats.npz"), sha: "20d44fae010d46b859ee6238609780eb7bd5bf82320bad17b826a5dcfa4ed658", bytes: 1_920, to: "stats.npz" },
    Piece { url: speech!("uncond.npz"), sha: "1c71c2b2836fd97f4c56eb21e258227650bbe0dcd906f64e2bba58e6ac09e76b", bytes: 52_732, to: "uncond.npz" },
    // How Hebrew is read, which its spelling doesn't say.
    Piece {
        url: "https://huggingface.co/notmax123/RenikudPlus/resolve/679c56ca449d41873fb8ff7711ddf7563d28198f/model_int8.onnx",
        sha: "0337468fad56eadf5ecc7becfdf21648a4d668de41de5bc27e860141b5afcadd",
        bytes: 311_605_741,
        to: "hebrew.onnx",
    },
];
/// Python and its libraries, about. They come by themselves, so there's no telling exactly.
const PYTHON_BYTES: u64 = 200_000_000;

fn home() -> PathBuf {
    george_home().join("blue")
}
fn code() -> PathBuf {
    home().join("code")
}
fn python() -> PathBuf {
    code().join(if cfg!(windows) { ".venv/Scripts/python.exe" } else { ".venv/bin/python" })
}

pub fn installed() -> bool {
    std::fs::read_to_string(home().join("ready")).is_ok_and(|v| v == RELEASE)
}

/// Why it can't run on this computer; empty when it can.
fn cannot() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        if cfg!(not(target_arch = "aarch64")) {
            return "Its voices need a Mac with Apple silicon. The Mac's own voices work on this one.";
        }
        let version = std::process::Command::new("/usr/bin/sw_vers").arg("-productVersion").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        if version.split('.').next().and_then(|v| v.trim().parse::<u32>().ok()).is_some_and(|v| v < 14) {
            return "It needs macOS 14 or later.";
        }
    }
    ""
}

#[derive(Serialize)]
pub struct Status {
    installed: bool,
    cannot: &'static str,
    bytes: u64,
}

#[tauri::command]
pub async fn blue_status() -> Status {
    Status { installed: installed(), cannot: cannot(), bytes: total() }
}

fn total() -> u64 {
    UV.bytes + PYTHON_BYTES + MODELS.iter().map(|p| p.bytes).sum::<u64>()
}

#[derive(Clone, Serialize)]
pub struct Progress {
    done: u64,
    total: u64,
    what: &'static str,
}

static BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
const CANCELLED: &str = "cancelled";

/// Fetch everything and see that it speaks. What's already there isn't fetched again, so
/// one that was stopped goes on from where it was.
#[tauri::command]
pub async fn blue_install(on_progress: Channel<Progress>) -> Result<(), String> {
    if !cannot().is_empty() {
        return Err(cannot().into());
    }
    if BUSY.swap(true, SeqCst) {
        return Err("It's already being installed.".into());
    }
    CANCEL.store(false, SeqCst);
    let result = install(&on_progress).await;
    BUSY.store(false, SeqCst);
    if let Err(e) = &result {
        crate::note(&format!("blue: {e}"));
    }
    result
}

#[tauri::command]
pub fn blue_cancel() {
    CANCEL.store(true, SeqCst);
}

#[tauri::command]
pub async fn blue_remove() -> Result<(), String> {
    if BUSY.load(SeqCst) {
        return Err("It's being installed. Stop that first.".into());
    }
    tauri::async_runtime::spawn_blocking(|| {
        rest();
        let _ = std::fs::remove_file(home().join("ready"));
        match std::fs::remove_dir_all(home()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn install(on_progress: &Channel<Progress>) -> Result<(), String> {
    let (home, models) = (home(), home().join("models"));
    std::fs::create_dir_all(&models).map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let mut before = 0;
    let tell = |done: u64, what: &'static str| drop(on_progress.send(Progress { done, total: total(), what }));

    tell(0, "Downloading");
    let packed = home.join(UV.to);
    fetch(&client, UV.url, Some(UV.sha), &packed, &|done| tell(done, "Downloading")).await?;
    before += UV.bytes;
    unpack(&packed, &home.join("uv"), if cfg!(windows) { 0 } else { 1 }).await?;

    // Its code, by the exact version. GitHub packs it anew each time, so it has no one sum.
    let packed = home.join(format!("{CODE}.tar.gz"));
    fetch(&client, &format!("https://github.com/maxmelichov/BlueTTS/archive/{CODE}.tar.gz"), None, &packed, &|_| {}).await?;
    unpack(&packed, &code(), 1).await?;

    for piece in MODELS {
        fetch(&client, piece.url, Some(piece.sha), &models.join(piece.to), &|done| tell(before + done, "Downloading the voices")).await?;
        before += piece.bytes;
    }

    tell(before, "Setting up");
    let progress = on_progress.clone();
    let from = before;
    tauri::async_runtime::spawn_blocking(move || set_up(from, &progress)).await.map_err(|e| e.to_string())??;

    tell(total() - 1, "Trying it");
    tauri::async_runtime::spawn_blocking(|| {
        rest();
        let home = self::home();
        let said = speak_with("שלום, אני ג'ורג'. Hello.", VOICES[0])?;
        if said.len() < 20_000 {
            return Err("It was installed, but said nothing.".to_string());
        }
        // What was needed only for installing.
        for spent in [home.join("cache"), home.join("uv")] {
            let _ = std::fs::remove_dir_all(spent);
        }
        let _ = std::fs::remove_file(home.join(UV.to));
        let _ = std::fs::remove_file(home.join(format!("{CODE}.tar.gz")));
        std::fs::write(home.join("ready"), RELEASE).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    tell(total(), "Ready");
    Ok(())
}

/// Python, and the libraries at the versions its authors locked.
fn set_up(from: u64, on_progress: &Channel<Progress>) -> Result<(), String> {
    let home = home();
    let uv = home.join("uv").join(if cfg!(windows) { "uv.exe" } else { "uv" });
    let log = std::fs::File::create(home.join("install.log")).map_err(|e| e.to_string())?;
    let mut child = sys::own_group(
        sys::command(uv)
            .args(["sync", "--frozen", "--no-dev", "--no-config", "--no-progress", "--python"])
            .arg(if cfg!(windows) { "cpython-3.12-windows-x86_64-none" } else { "3.12" })
            .current_dir(code())
            .env("UV_PYTHON_PREFERENCE", "only-managed")
            .env("UV_PYTHON_INSTALL_DIR", home.join("python"))
            .env("UV_CACHE_DIR", home.join("cache"))
            .env_remove("VIRTUAL_ENV"),
    )
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(log)
    .spawn()
    .map_err(|e| e.to_string())?;
    let began = Instant::now();
    loop {
        if CANCEL.load(SeqCst) {
            sys::stop_group(child.id());
            let _ = child.wait();
            return Err(CANCELLED.into());
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if status.success() {
                return Ok(());
            }
            let said = std::fs::read_to_string(home.join("install.log")).unwrap_or_default();
            let last: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).rev().take(3).collect();
            return Err(format!("Setting it up didn't work: {}", last.into_iter().rev().collect::<Vec<_>>().join(" ").chars().take(400).collect::<String>()));
        }
        // It says nothing of how far along it is. Most are done in a minute or two, so the
        // bar nears the end and never claims to be there.
        let part = 1.0 - (-began.elapsed().as_secs_f64() / 45.0).exp();
        let _ = on_progress.send(Progress { done: from + (PYTHON_BYTES as f64 * 0.95 * part) as u64, total: total(), what: "Setting up" });
        std::thread::sleep(Duration::from_millis(400));
    }
}

/// A file's SHA-256, in hex.
pub(crate) fn sum(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        match std::io::Read::read(&mut file, &mut buffer).ok()? {
            0 => break,
            n => hash.update(&buffer[..n]),
        }
    }
    Some(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Fetch a file, going on from a part of it that's there. It counts only if it's exactly
/// what was expected.
async fn fetch(client: &reqwest::Client, url: &str, sha: Option<&str>, to: &Path, done: &impl Fn(u64)) -> Result<(), String> {
    const CUT: &str = "The download was cut off. Press download again to continue it.";
    if to.is_file() {
        done(std::fs::metadata(to).map(|m| m.len()).unwrap_or(0));
        return Ok(());
    }
    let mut name = to.as_os_str().to_owned();
    name.push(".part");
    let part = PathBuf::from(name);
    let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let mut request = client.get(url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let mut response = request.send().await.map_err(|_| "Couldn't reach the download server. Check the internet connection.".to_string())?;
    let status = response.status().as_u16();
    // 416: all of it was here already.
    if status != 416 {
        if !response.status().is_success() {
            return Err(format!("The download server answered {status}."));
        }
        let resumed = status == 206;
        let mut got = if resumed { have } else { 0 };
        let mut file = std::fs::OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(&part).map_err(|e| e.to_string())?;
        let (mut heard, mut told) = (Instant::now(), Instant::now());
        loop {
            let next = tokio::time::timeout(Duration::from_millis(300), response.chunk()).await;
            if CANCEL.load(SeqCst) {
                return Err(CANCELLED.into());
            }
            match next {
                Err(_) if heard.elapsed() < Duration::from_secs(45) => continue,
                Err(_) | Ok(Err(_)) => return Err(CUT.into()),
                Ok(Ok(None)) => break,
                Ok(Ok(Some(chunk))) => {
                    heard = Instant::now();
                    file.write_all(&chunk).map_err(|e| e.to_string())?;
                    got += chunk.len() as u64;
                    if told.elapsed() > Duration::from_millis(120) {
                        told = Instant::now();
                        done(got);
                    }
                }
            }
        }
        file.flush().map_err(|e| e.to_string())?;
    }
    if let Some(sha) = sha {
        let of = part.clone();
        let is = tauri::async_runtime::spawn_blocking(move || sum(&of)).await.map_err(|e| e.to_string())?;
        if is.as_deref() != Some(sha) {
            let _ = std::fs::remove_file(&part);
            return Err("What came down isn't what was expected. Check the internet connection and try again.".into());
        }
    }
    std::fs::rename(&part, to).map_err(|e| e.to_string())
}

/// Both a Mac and Windows have `tar`, and theirs opens zip files too.
async fn unpack(packed: &Path, to: &Path, strip: u32) -> Result<(), String> {
    let (packed, to) = (packed.to_path_buf(), to.to_path_buf());
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        let tar = if cfg!(windows) { format!("{}\\System32\\tar.exe", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into())) } else { "/usr/bin/tar".into() };
        let ok = sys::command(tar).arg("-xf").arg(&packed).arg("-C").arg(&to).args(["--strip-components", &strip.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if ok.is_ok_and(|s| s.success()) {
            return Ok(());
        }
        let _ = std::fs::remove_file(&packed);
        Err("What came down couldn't be unpacked. Try again.".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/* ── Speaking ── */

/// It, running: loading takes seconds, so it stays.
struct Running {
    child: Child,
    input: ChildStdin,
    said: Receiver<Value>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn start() -> Result<Running, String> {
    let worker = home().join("worker.py");
    std::fs::write(&worker, WORKER).map_err(|e| e.to_string())?;
    let log = std::fs::File::create(home().join("worker.log")).map_err(|e| e.to_string())?;
    let mut child = sys::command(python())
        .arg(&worker)
        .arg(code())
        .arg(home().join("models"))
        .current_dir(code())
        // Everything it needs is here. It has no business asking for more.
        .env("HF_HUB_OFFLINE", "1")
        .env("PYTHONUTF8", "1")
        .env_remove("PYTHONPATH")
        .env_remove("PYTHONHOME")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(log)
        .spawn()
        .map_err(|e| format!("The voice didn't start: {e}"))?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else { return Err("The voice didn't start.".into()) };
    let (tell, said) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if let Ok(value) = serde_json::from_str(&line) {
                if tell.send(value).is_err() {
                    break;
                }
            }
        }
    });
    let mut running = Running { child, input, said };
    match running.said.recv_timeout(Duration::from_secs(120)) {
        Ok(first) if first["ready"] == true => Ok(running),
        _ => {
            let _ = running.child.kill();
            let _ = running.child.wait();
            let log = std::fs::read_to_string(home().join("worker.log")).unwrap_or_default();
            Err(format!("The voice didn't start. {}", log.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default()))
        }
    }
}

/// A WAV of the text.
fn speak_with(text: &str, voice: &str) -> Result<Vec<u8>, String> {
    let mut slot = RUNNING.lock().map_err(|e| e.to_string())?;
    if slot.as_mut().is_some_and(|r| r.child.try_wait().ok().flatten().is_some()) {
        *slot = None;
    }
    if slot.is_none() {
        *slot = Some(start()?);
    }
    let Some(running) = slot.as_mut() else { return Err("The voice didn't start.".into()) };
    let line = json!({ "text": text, "voice": voice }).to_string() + "\n";
    let answer = running.input.write_all(line.as_bytes()).and_then(|()| running.input.flush()).ok().and_then(|()| running.said.recv_timeout(Duration::from_secs(60)).ok());
    let Some(answer) = answer else {
        // What it says later would be taken for the answer to something else.
        if let Some(mut gone) = slot.take() {
            let _ = gone.child.kill();
            let _ = gone.child.wait();
        }
        return Err("The voice stopped answering. Try again.".into());
    };
    if let Some(why) = answer["error"].as_str() {
        crate::note(&format!("blue: couldn't say something: {why}"));
        return Err("The voice couldn't say that.".into());
    }
    STANDARD.decode(answer["wav"].as_str().unwrap_or_default()).map_err(|e| e.to_string())
}

pub async fn wav(text: &str, voice: &str) -> Result<Vec<u8>, String> {
    let (text, voice) = (text.to_string(), voice.to_string());
    tauri::async_runtime::spawn_blocking(move || speak_with(&text, &voice)).await.map_err(|e| e.to_string())?
}

/// Have it loaded by the time there's something to say.
#[tauri::command]
pub async fn blue_warm() {
    if !installed() {
        return;
    }
    let _ = tauri::async_runtime::spawn_blocking(|| {
        if let Ok(mut slot) = RUNNING.lock() {
            if slot.is_none() {
                match start() {
                    Ok(running) => *slot = Some(running),
                    Err(e) => crate::note(&format!("blue: {e}")),
                }
            }
        }
    })
    .await;
}

/// Let it go.
pub fn rest() {
    if let Some(mut running) = RUNNING.lock().ok().and_then(|mut slot| slot.take()) {
        let _ = running.child.kill();
        let _ = running.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fetches it for real into a folder of its own, and has it speak:
    /// `BLUE_HOME=/tmp/x cargo test -- --ignored --nocapture blue_installs`
    #[test]
    #[ignore]
    fn blue_installs_and_speaks() {
        let place = std::env::var("BLUE_HOME").expect("somewhere to put it");
        for name in ["HOME", "USERPROFILE"] {
            std::env::set_var(name, &place);
        }
        let began = Instant::now();
        let last = Mutex::new(0);
        let progress = Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(text) = body {
                let p: Value = serde_json::from_str(&text).unwrap();
                let percent = p["done"].as_u64().unwrap() * 20 / p["total"].as_u64().unwrap();
                if std::mem::replace(&mut *last.lock().unwrap(), percent) != percent {
                    println!("{:>3}% {}", percent * 5, p["what"]);
                }
            }
            Ok(())
        });
        tauri::async_runtime::block_on(blue_install(progress)).unwrap();
        println!("installed in {:?}", began.elapsed());
        assert!(installed());
        for (name, text) in [("he", "פתחתי את וואטסאפ, ואין שם הודעות חדשות."), ("en", "I opened the calculator, and the answer is 888."), ("de", "Ich habe das Programm für dich geöffnet."), ("es", "La calculadora está abierta en la pantalla.")] {
            let began = Instant::now();
            let wav = tauri::async_runtime::block_on(super::wav(text, "noa")).unwrap();
            println!("{name}: {} bytes in {:?}", wav.len(), began.elapsed());
            std::fs::write(Path::new(&place).join(format!("{name}.wav")), wav).unwrap();
        }
        rest();
    }
}

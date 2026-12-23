//! George on the user's Android phone. The phone app connects here over the same Wi-Fi or
//! over Tailscale; the Mac sends it commands (a picture, a tap, some text) and it sends
//! back speech to answer. `PHONE.md` is the agreement between the two sides.
//!
//! Others share those networks, so a phone has to be paired once with a code shown on this
//! Mac. After that each side proves it has the key without sending it, and everything said
//! is sealed with keys made from it.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aes_gcm::{aead::Aead, Aes256Gcm};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::{SinkExt, StreamExt};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Sha256;
use tauri::{ipc::Channel, AppHandle, Emitter};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::{protocol::WebSocketConfig, Message};

use crate::{confirm, detect::data_dir, now_ms};

pub const PORT: u16 = 7430;
const BIGGEST: usize = 8 * 1024 * 1024;
/// Connections that haven't proved who they are yet: few, and not for long.
const STRANGERS: usize = 6;
const STRANGER_TIME: Duration = Duration::from_secs(20);
const PAIRING_MS: u64 = 5 * 60 * 1000;
/// No I, L, O or U, which are easily taken for something else.
const CODE_LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
#[cfg(target_os = "macos")]
const SERVICE: &std::ffi::CStr = c"_george._tcp";

static KNOCKING: Mutex<Vec<IpAddr>> = Mutex::new(Vec::new());
static LINKS: Mutex<Vec<Arc<Link>>> = Mutex::new(Vec::new());
static PAIRING: Mutex<Option<Pairing>> = Mutex::new(None);
/// The phone whose request the Mac itself is working on: questions go there too.
static ASKING_FOR: Mutex<Option<String>> = Mutex::new(None);

struct Pairing {
    code: String,
    until: u64,
}

/// A phone that was paired.
#[derive(Clone, Serialize, Deserialize)]
struct Paired {
    device: String,
    name: String,
    key: String,
}

/// A phone that's connected, and has proved which one it is.
pub struct Link {
    pub device: String,
    pub name: String,
    out: tokio::sync::mpsc::UnboundedSender<Message>,
    results: Mutex<HashMap<u64, mpsc::Sender<Value>>>,
    answers: Mutex<HashMap<String, mpsc::Sender<bool>>>,
    next: AtomicU64,
    /// The request the phone made last, or allowed: commands say it's what they're for.
    request: Mutex<String>,
    /// One asked for at this computer, until the phone's user has allowed it.
    begun: Mutex<Option<(String, tokio::sync::mpsc::UnboundedSender<Value>)>>,
    touched: AtomicU64,
    stopped: AtomicU64,
    /// Unpaired while connected: nothing more is taken from it.
    closed: std::sync::atomic::AtomicBool,
    /// George's web app in a browser, rather than the Android app: it has no hands.
    pub web: bool,
    /// Raised each time it asks for pictures of the screen, or to stop them: a stream that
    /// finds it changed ends.
    watching: AtomicU64,
}

/// What a phone said no to, in a word and for people.
pub struct Refusal {
    pub code: String,
    pub say: String,
    pub label: String,
}

impl Link {
    fn send(&self, message: Value) -> bool {
        self.out.send(Message::text(message.to_string())).is_ok()
    }

    fn send_close(&self) {
        let _ = self.out.send(Message::Close(None));
    }

    /// Have the phone do something, and wait until it has.
    pub fn ask(&self, cmd: &str, mut fields: Value) -> Result<Value, Refusal> {
        let gone = || Refusal { code: "gone".into(), say: "The phone isn't connected any more.".into(), label: String::new() };
        let id = self.next.fetch_add(1, SeqCst);
        let (tell, told) = mpsc::channel();
        self.results.lock().map_err(|_| gone())?.insert(id, tell);
        fields["t"] = json!("do");
        fields["id"] = json!(id);
        fields["cmd"] = json!(cmd);
        if let Ok(request) = self.request.lock() {
            if !request.is_empty() {
                fields["req"] = json!(*request);
            }
        }
        let sent = self.send(fields);
        let answer = if sent { told.recv_timeout(Duration::from_secs(15)).ok() } else { None };
        if let Ok(mut results) = self.results.lock() {
            results.remove(&id);
        }
        let answer = answer.ok_or_else(gone)?;
        if answer["ok"].as_bool().unwrap_or(false) {
            return Ok(answer);
        }
        let text = |k: &str| answer[k].as_str().unwrap_or_default().to_string();
        let (code, say) = (text("error"), text("say"));
        Err(Refusal { say: if say.is_empty() { format!("The phone couldn't do it ({code}).") } else { say }, code, label: text("label") })
    }

    /// Ask the user on the phone's screen before something that can't be taken back.
    pub fn confirm(&self, what: &str, strict: bool) -> bool {
        let id = format!("p{}", self.next.fetch_add(1, SeqCst));
        let ms: u64 = if strict { 30_000 } else { 6_000 };
        let (tell, told) = mpsc::channel();
        if let Ok(mut answers) = self.answers.lock() {
            answers.insert(id.clone(), tell);
        }
        // The phone answers either way when the time is up. Silence is never a yes.
        let yes = self.send(json!({ "t": "confirm", "id": id, "what": what, "strict": strict, "ms": ms }))
            && told.recv_timeout(Duration::from_millis(ms + 5_000)).unwrap_or(false);
        if let Ok(mut answers) = self.answers.lock() {
            answers.remove(&id);
        }
        yes
    }

    pub fn touched_since(&self, at: u64) -> bool {
        self.touched.load(SeqCst) > at
    }
    pub fn stopped_since(&self, at: u64) -> bool {
        self.stopped.load(SeqCst) > at
    }
    pub fn quiet_for(&self) -> u64 {
        now_ms().saturating_sub(self.touched.load(SeqCst))
    }
}

pub fn link(device: &str) -> Option<Arc<Link>> {
    LINKS.lock().ok()?.iter().find(|l| l.device == device).cloned()
}

/// Let a phone know which version of its app is the newest. It says so to its user if that
/// isn't the one it has.
fn tell_of(link: &Link) {
    if let Some(phone) = crate::release::for_phones() {
        link.send(json!({ "t": "newest", "name": phone.name, "code": phone.code, "url": phone.url }));
    }
}

pub fn tell_of_newer() {
    if let Ok(links) = LINKS.lock() {
        links.iter().for_each(|l| tell_of(l));
    }
}

/// Put a question the bar is asking to the phone as well, when the request came from
/// there: the user may be nowhere near the Mac. Says whether it did.
pub fn relay_confirm(id: u64, what: &str, strict: bool, ms: u64) -> bool {
    let Some(link) = ASKING_FOR.lock().ok().and_then(|d| d.clone()).and_then(|d| link(&d)) else { return false };
    link.send(json!({ "t": "confirm", "id": format!("m{id}"), "what": what, "strict": strict, "ms": ms }))
}

fn random(bytes: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0; bytes];
    getrandom::fill(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

fn proof(key: &[u8], text: &str) -> Option<Hmac<Sha256>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).ok()?;
    mac.update(text.as_bytes());
    Some(mac)
}

fn phones_file() -> PathBuf {
    data_dir().join("phones.json")
}

fn paired() -> Vec<Paired> {
    std::fs::read_to_string(phones_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// The keys open this Mac to whoever has them: only the user may read the file.
fn save(phones: &[Paired]) -> Result<(), String> {
    use std::io::Write;
    let fresh = phones_file().with_extension("new");
    let _ = std::fs::remove_file(&fresh);
    let text = serde_json::to_string(phones).map_err(|e| e.to_string())?;
    crate::sys::private(std::fs::OpenOptions::new().create_new(true).write(true))
        .open(&fresh)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .and_then(|()| std::fs::rename(&fresh, phones_file()))
        .map_err(|e| e.to_string())
}

/// This computer's own addresses a phone may reach it at: the local network's first, then
/// Tailscale's.
#[cfg(windows)]
fn addresses() -> Vec<Ipv4Addr> {
    let (near, far): (Vec<_>, Vec<_>) = crate::win::addresses().into_iter().filter(|(ip, _)| ip.is_private() || on_tailnet(*ip)).partition(|(ip, _)| !on_tailnet(*ip));
    near.into_iter().chain(far).map(|(ip, _)| ip).collect()
}

#[cfg(target_os = "macos")]
fn addresses() -> Vec<Ipv4Addr> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    let (mut near, mut far) = (Vec::new(), Vec::new());
    unsafe {
        if libc::getifaddrs(&mut list) != 0 {
            return near;
        }
        let mut at = list;
        while !at.is_null() {
            let address = (*at).ifa_addr;
            let up = (*at).ifa_flags as i32 & (libc::IFF_UP | libc::IFF_RUNNING) == libc::IFF_UP | libc::IFF_RUNNING;
            if up && !address.is_null() && (*address).sa_family as i32 == libc::AF_INET {
                let ip = Ipv4Addr::from(u32::from_be((*(address as *const libc::sockaddr_in)).sin_addr.s_addr));
                // Some networks hand out addresses in Tailscale's range. Tailscale's is a
                // tunnel; Wi-Fi and Ethernet are "en".
                let name = std::ffi::CStr::from_ptr((*at).ifa_name).to_bytes();
                if on_tailnet(ip) && name.starts_with(b"utun") {
                    far.push(ip);
                } else if ip.is_private() && name.starts_with(b"en") {
                    near.push(ip);
                }
            }
            at = (*at).ifa_next;
        }
        libc::freeifaddrs(list);
    }
    near.append(&mut far);
    near.dedup();
    near
}

/// 100.64.0.0/10, which Tailscale hands out.
fn on_tailnet(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 100 && (64..128).contains(&b)
}

/// Says on the local network that George is here, for as long as it's kept: a Mac's
/// address there changes, and the phone has to find it again.
#[cfg(target_os = "macos")]
struct Notice(*mut std::ffi::c_void);
#[cfg(target_os = "macos")]
unsafe impl Send for Notice {}

#[cfg(target_os = "macos")]
extern "C" {
    #[allow(clippy::too_many_arguments)]
    fn DNSServiceRegister(
        service: *mut *mut std::ffi::c_void, flags: u32, interface: u32, name: *const libc::c_char, kind: *const libc::c_char, domain: *const libc::c_char,
        host: *const libc::c_char, port_be: u16, txt_len: u16, txt: *const std::ffi::c_void, done: *const std::ffi::c_void, context: *mut std::ffi::c_void,
    ) -> i32;
    fn DNSServiceRefDeallocate(service: *mut std::ffi::c_void);
}

#[cfg(target_os = "macos")]
impl Notice {
    fn put_up() -> Option<Self> {
        let mut service = std::ptr::null_mut();
        let none = std::ptr::null();
        let failed = unsafe { DNSServiceRegister(&mut service, 0, 0, c"George".as_ptr(), SERVICE.as_ptr(), none, none, PORT.to_be(), 0, none.cast(), none.cast(), std::ptr::null_mut()) };
        (failed == 0).then_some(Notice(service))
    }
}

#[cfg(windows)]
struct Notice(mdns_sd::ServiceDaemon);

#[cfg(windows)]
impl Notice {
    fn put_up() -> Option<Self> {
        let daemon = mdns_sd::ServiceDaemon::new().ok()?;
        let near: Vec<IpAddr> = addresses().into_iter().filter(|ip| !on_tailnet(*ip)).map(IpAddr::V4).collect();
        let host = format!("{}.local.", crate::sys::computer_name().to_lowercase());
        let about = mdns_sd::ServiceInfo::new("_george._tcp.local.", "George", &host, &near[..], PORT, None).ok()?;
        daemon.register(about).ok()?;
        Some(Notice(daemon))
    }
}

#[cfg(windows)]
impl Drop for Notice {
    fn drop(&mut self) {
        let _ = self.0.shutdown();
    }
}

#[cfg(target_os = "macos")]
impl Drop for Notice {
    fn drop(&mut self) {
        unsafe { DNSServiceRefDeallocate(self.0) };
    }
}

fn invited() -> bool {
    PAIRING.lock().is_ok_and(|p| p.as_ref().is_some_and(|p| p.until > now_ms()))
}

/// Listen on this Mac's addresses, and on the Mac itself for trying things out. Only
/// once a phone is paired or being paired: until then there's nothing to listen for.
pub fn serve(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let reachable = addresses();
            if reachable.is_empty() || (paired().is_empty() && !invited()) {
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
            let mut listening = tokio::task::JoinSet::new();
            for ip in reachable.iter().chain([&Ipv4Addr::LOCALHOST]) {
                match TcpListener::bind(SocketAddr::new(IpAddr::V4(*ip), PORT)).await {
                    Ok(listener) => drop(listening.spawn(welcome(app.clone(), listener))),
                    Err(e) => crate::note(&format!("phone: can't listen: {e}")),
                }
            }
            if listening.is_empty() {
                tokio::time::sleep(Duration::from_secs(15)).await;
                continue;
            }
            let _notice = Notice::put_up();
            crate::note("phone: listening");
            // Networks come and go, and with them the addresses. Dropping the set closes
            // its listeners; phones that are already connected stay.
            while addresses() == reachable && (invited() || !paired().is_empty()) {
                tokio::time::sleep(Duration::from_secs(4)).await;
            }
        }
    });
}

/// See to whoever comes to one of the addresses.
async fn welcome(app: AppHandle, listener: TcpListener) {
    loop {
        let Ok((stream, from)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        // Few from any one machine, so one that only knocks can't keep the phone out.
        let crowded = KNOCKING.lock().map_or(true, |k| k.len() >= STRANGERS * 8 || k.iter().filter(|ip| **ip == from.ip()).count() >= STRANGERS);
        if crowded {
            continue;
        }
        if let Ok(mut knocking) = KNOCKING.lock() {
            knocking.push(from.ip());
        }
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let who = tokio::time::timeout(STRANGER_TIME, greet(stream, from.ip().is_loopback())).await;
            // When a phone can't get in, this tells one that never got here from one turned away.
            crate::note(&format!("phone: {} came, {}", from.ip(), match &who {
                Ok(Some(_)) => "let in",
                Ok(None) => "done at the door",
                Err(_) => "said nothing",
            }));
            if let Ok(mut knocking) = KNOCKING.lock() {
                if let Some(at) = knocking.iter().position(|ip| *ip == from.ip()) {
                    knocking.swap_remove(at);
                }
            }
            if let Ok(Some((socket, seals, phone, web))) = who {
                attend(app, socket, seals, phone, web).await;
            }
        });
    }
}

/// One direction of a conversation: each message is sealed with the next number, so none
/// can be read, changed, left out, repeated or put in by anyone in between.
struct Seal {
    cipher: Aes256Gcm,
    count: u64,
}

impl Seal {
    fn new(key: &[u8], who: &str, nonces: &str) -> Option<Self> {
        let key = proof(key, &format!("{who}-seals:{nonces}"))?.finalize().into_bytes();
        Some(Seal { cipher: <Aes256Gcm as aes_gcm::KeyInit>::new_from_slice(key.as_slice()).ok()?, count: 0 })
    }

    fn number(&mut self) -> [u8; 12] {
        let mut number = [0; 12];
        number[4..].copy_from_slice(&self.count.to_be_bytes());
        self.count += 1;
        number
    }

    fn close(&mut self, text: &str) -> Option<Message> {
        let number = self.number();
        self.cipher.encrypt(&number.into(), text.as_bytes()).ok().map(Message::binary)
    }

    fn open(&mut self, sealed: &[u8]) -> Option<Value> {
        let number = self.number();
        serde_json::from_slice(&self.cipher.decrypt(&number.into(), sealed).ok()?).ok()
    }
}

/// The Mac's seal, and the phone's.
struct Seals {
    ours: Seal,
    theirs: Seal,
}

type Socket = tokio_tungstenite::WebSocketStream<TcpStream>;

async fn hear(socket: &mut Socket) -> Option<Value> {
    loop {
        match socket.next().await? {
            // Nothing said before proving who you are is long.
            Ok(Message::Text(text)) if text.len() > 4096 => return None,
            Ok(Message::Text(text)) => return serde_json::from_str(&text).ok(),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

async fn tell(socket: &mut Socket, message: Value) -> Option<()> {
    socket.send(Message::text(message.to_string())).await.ok()
}

/// Find out who's there. Nothing but pairing or proving the key gets past here.
async fn greet(stream: TcpStream, from_here: bool) -> Option<(Socket, Seals, Paired, bool)> {
    let _ = stream.set_nodelay(true);
    let limits = WebSocketConfig::default().max_message_size(Some(BIGGEST)).max_frame_size(Some(BIGGEST));
    // A web page open in a browser somewhere can reach sockets too, and says where it's from.
    #[allow(clippy::result_large_err)]
    // Only George's own web app may, through Tailscale: see web.rs.
    let web = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let marked = web.clone();
    let no_browsers = move |request: &tokio_tungstenite::tungstenite::handshake::server::Request, response| {
        let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
        let browser = request.headers().contains_key("origin");
        let ours = browser && crate::web::lets_in(from_here, header("origin"), header("tailscale-user-login"));
        marked.store(ours, SeqCst);
        if (browser && !ours) || request.uri().path() != "/phone" {
            let mut refusal = tokio_tungstenite::tungstenite::handshake::server::ErrorResponse::new(None);
            *refusal.status_mut() = tokio_tungstenite::tungstenite::http::StatusCode::FORBIDDEN;
            return Err(refusal);
        }
        Ok(response)
    };
    let mut socket = tokio_tungstenite::accept_hdr_async_with_config(stream, no_browsers, Some(limits)).await.ok()?;
    let first = hear(&mut socket).await?;
    if first["t"] != "hello" || first["v"].as_u64() != Some(2) {
        tell(&mut socket, json!({ "t": "refused", "why": crate::sys::worded("The George app on the phone and on the Mac don't match. Update both.") })).await;
        let _ = socket.close(None).await;
        return None;
    }
    let device = first["device"].as_str()?;
    let pairing = device == "new";
    let phone = paired().into_iter().find(|p| p.device == device);
    let key = match (&phone, pairing) {
        (Some(phone), false) => STANDARD.decode(&phone.key).ok()?,
        (_, true) => match PAIRING.lock().ok()?.as_ref().filter(|p| p.until > now_ms()) {
            Some(pairing) => pairing.code.clone().into_bytes(),
            None => Vec::new(),
        },
        _ => Vec::new(),
    };
    if key.is_empty() {
        let no = if pairing { json!({ "t": "refused", "why": crate::sys::worded(SPENT) }) } else { json!({ "t": "unpaired" }) };
        tell(&mut socket, no).await;
        let _ = socket.close(None).await;
        return None;
    }
    let nonces = format!("{}:{}", first["nonce"].as_str()?, STANDARD.encode(random(32).ok()?));
    let ours = STANDARD.encode(proof(&key, &format!("mac:{nonces}"))?.finalize().into_bytes());
    tell(&mut socket, json!({ "t": "challenge", "nonce": nonces.split_once(':')?.1, "proof": ours })).await?;
    let reply = hear(&mut socket).await?;
    let theirs = STANDARD.decode(reply["proof"].as_str()?).ok()?;
    // Compared in constant time.
    proof(&key, &format!("phone:{nonces}"))?.verify_slice(&theirs).ok()?;
    let mut seals = Seals { ours: Seal::new(&key, "mac", &nonces)?, theirs: Seal::new(&key, "phone", &nonces)? };
    let Some(phone) = phone.filter(|_| !pairing) else {
        // It has the code. What it's given goes back sealed, like everything from here on.
        let asked = loop {
            match socket.next().await? {
                Ok(Message::Binary(sealed)) if sealed.len() <= 4096 => break seals.theirs.open(&sealed)?,
                Ok(Message::Ping(_) | Message::Pong(_)) => {}
                _ => return None,
            }
        };
        let answer = match take_in(&key, asked["name"].as_str().unwrap_or("Phone")) {
            Ok(phone) => json!({ "t": "paired", "device": phone.device, "key": phone.key }),
            Err(why) => json!({ "t": "refused", "why": why }),
        };
        let _ = socket.send(seals.ours.close(&answer.to_string())?).await;
        let _ = socket.close(None).await;
        return None;
    };
    let mac = crate::sys::computer_name();
    let ready = json!({ "t": "ready", "mac": mac, "hosts": addresses() });
    socket.send(seals.ours.close(&ready.to_string())?).await.ok()?;
    Some((socket, seals, phone, web.load(SeqCst)))
}

const SPENT: &str = "That code isn't right, or it has expired. Show a new one on the Mac.";

/// Take in a phone that proved it has the code on this Mac's screen. The code works once.
fn take_in(code: &[u8], name: &str) -> Result<Paired, String> {
    let mut slot = PAIRING.lock().map_err(|e| e.to_string())?;
    if !slot.as_ref().is_some_and(|p| p.code.as_bytes() == code && p.until > now_ms()) {
        return Err(crate::sys::worded(SPENT));
    }
    *slot = None;
    let device: String = random(8)?.iter().map(|b| format!("{b:02x}")).collect();
    let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    let phone = Paired { device, name, key: STANDARD.encode(random(32)?) };
    let mut phones = paired();
    phones.push(phone.clone());
    save(&phones)?;
    crate::note("phone: paired");
    Ok(phone)
}

/// Look after a connected phone until it goes.
async fn attend(app: AppHandle, socket: Socket, seals: Seals, phone: Paired, web: bool) {
    let (out, mut outgoing) = tokio::sync::mpsc::unbounded_channel();
    let link = Arc::new(Link {
        device: phone.device,
        name: phone.name,
        out,
        results: Mutex::default(),
        answers: Mutex::default(),
        next: AtomicU64::new(1),
        request: Mutex::default(),
        begun: Mutex::default(),
        touched: AtomicU64::new(0),
        stopped: AtomicU64::new(0),
        closed: Default::default(),
        web,
        watching: AtomicU64::new(0),
    });
    if let Ok(mut links) = LINKS.lock() {
        // A phone that comes back replaces the connection it lost.
        links.retain(|l| l.device != link.device);
        links.push(link.clone());
    }
    let _ = app.emit("phone:state", ());
    crate::note("phone: connected");
    tell_of(&link);
    let (mut to, mut from) = socket.split();
    let Seals { mut ours, mut theirs } = seals;
    let mut heard_at = tokio::time::Instant::now();
    let mut beat = tokio::time::interval(Duration::from_secs(20));
    loop {
        tokio::select! {
            message = outgoing.recv() => match message {
                Some(message) => {
                    let last = message.is_close();
                    let message = match &message {
                        Message::Text(text) => match ours.close(text) {
                            Some(sealed) => sealed,
                            None => break,
                        },
                        _ => message,
                    };
                    if to.send(message).await.is_err() || last { break }
                }
                None => break,
            },
            message = from.next() => match message {
                Some(Ok(Message::Binary(sealed))) => {
                    heard_at = tokio::time::Instant::now();
                    // One that doesn't open isn't from the phone.
                    let Some(value) = theirs.open(&sealed) else { break };
                    listen(&app, &link, value);
                }
                Some(Ok(Message::Text(_) | Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => heard_at = tokio::time::Instant::now(),
            },
            _ = beat.tick() => {
                let replaced = !LINKS.lock().is_ok_and(|l| l.iter().any(|l| Arc::ptr_eq(l, &link)));
                if replaced || heard_at.elapsed() > Duration::from_secs(65) || to.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
    if let Ok(mut links) = LINKS.lock() {
        links.retain(|l| !Arc::ptr_eq(l, &link));
    }
    // Whatever was waiting for it shouldn't wait out its time.
    if let Ok(mut results) = link.results.lock() {
        results.clear();
    }
    if let Ok(mut answers) = link.answers.lock() {
        answers.clear();
    }
    if let Ok(mut begun) = link.begun.lock() {
        *begun = None;
    }
    link.stopped.store(now_ms(), SeqCst);
    let _ = app.emit("phone:state", ());
    crate::note("phone: gone");
}

fn listen(app: &AppHandle, link: &Arc<Link>, message: Value) {
    if link.closed.load(SeqCst) {
        return;
    }
    match message["t"].as_str().unwrap_or_default() {
        "result" => {
            let waiting = message["id"].as_u64().and_then(|id| link.results.lock().ok()?.remove(&id));
            if let Some(waiting) = waiting {
                let _ = waiting.send(message);
            }
        }
        "confirm_answer" => {
            let (id, yes) = (message["id"].as_str().unwrap_or_default(), message["yes"].as_bool().unwrap_or(false));
            if let Some(ours) = id.strip_prefix('m').and_then(|n| n.parse().ok()) {
                // A question from the Mac's own bar, and only if this phone was asked it.
                if ASKING_FOR.lock().is_ok_and(|d| d.as_deref() == Some(link.device.as_str())) {
                    confirm::confirm_answer(ours, yes, None);
                }
            } else if let Some(waiting) = link.answers.lock().ok().and_then(|mut a| a.remove(id)) {
                let _ = waiting.send(yes);
            }
        }
        // The chats are the window's to tell of.
        "chats" | "chat" => {
            let _ = app.emit_to("main", "phone:chats", json!({ "device": link.device, "id": message["id"].as_str() }));
        }
        // Overheard with no button held. It's no request yet: the phone makes it one.
        "hear" => {
            let yes = |k: &str| message[k].as_bool().unwrap_or(false);
            let _ = app.emit_to("main", "phone:hear", json!({
                "device": link.device, "id": message["id"], "wav": message["wav"],
                "awake": yes("awake"), "speaking": yes("speaking"), "asking": yes("asking"),
            }));
        }
        "begun" => {
            if let Ok(begun) = link.begun.lock() {
                if let Some((_, tell)) = begun.as_ref().filter(|(id, _)| message["id"] == id.as_str()) {
                    let _ = tell.send(message);
                }
            }
        }
        "touched" => link.touched.store(now_ms(), SeqCst),
        // Pictures of this Mac's screen, for as long as it wants them. Only the web app asks.
        "watch" => {
            let turn = link.watching.fetch_add(1, SeqCst) + 1;
            if message["on"].as_bool().unwrap_or(false) {
                let width = message["width"].as_f64().unwrap_or(720.0).clamp(240.0, 1600.0);
                watch(link.clone(), turn, width);
            }
        }
        // Tell it of changes to the chats as they happen, rather than only when it asks.
        "follow" => {
            let _ = app.emit_to("main", "phone:follow", json!({ "device": link.device, "on": message["on"].as_bool().unwrap_or(true) }));
        }
        "stop" => {
            link.stopped.store(now_ms(), SeqCst);
            let _ = app.emit("phone:stop", json!({ "device": link.device }));
        }
        // The window transcribes and answers, with the settings it keeps.
        "audio" | "say" => {
            if let (Ok(mut request), Some(id)) = (link.request.lock(), message["id"].as_str()) {
                *request = id.to_string();
            }
            let _ = app.emit_to("main", "phone:request", json!({
                "device": link.device, "name": link.name, "id": message["id"], "wav": message["wav"], "text": message["text"], "chat": message["chat"],
                "target": if message["target"] == "mac" { "mac" } else { "phone" },
            }));
        }
        _ => {}
    }
}

/// Send pictures of the screen, about one a second, until asked to stop or gone.
fn watch(link: Arc<Link>, turn: u64, width: f64) {
    std::thread::spawn(move || {
        let mut last_problem = String::new();
        // Ten minutes at most without being asked again: a phone left on a table shouldn't
        // keep the Mac taking pictures.
        let until = now_ms() + 10 * 60 * 1000;
        while link.watching.load(SeqCst) == turn && !link.closed.load(SeqCst) && now_ms() < until {
            let began = now_ms();
            let alive = match crate::live::mirror(width) {
                Ok((jpeg, w, h)) => {
                    last_problem.clear();
                    link.send(json!({ "t": "frame", "jpeg": STANDARD.encode(jpeg), "w": w, "h": h }))
                }
                Err(problem) if problem != last_problem => {
                    last_problem = problem.clone();
                    link.send(json!({ "t": "frame", "error": problem }))
                }
                Err(_) => true,
            };
            let gone = !LINKS.lock().is_ok_and(|l| l.iter().any(|l| Arc::ptr_eq(l, &link)));
            if !alive || gone {
                break;
            }
            std::thread::sleep(Duration::from_millis(1000u64.saturating_sub(now_ms() - began).max(250)));
        }
    });
}

#[derive(Serialize)]
pub struct Phone {
    device: String,
    name: String,
    connected: bool,
    /// Connected through the web app, which has no hands on the phone.
    web: bool,
}

#[tauri::command]
pub fn phones() -> Vec<Phone> {
    paired()
        .into_iter()
        .map(|p| {
            let link = link(&p.device);
            Phone { connected: link.is_some(), web: link.is_some_and(|l| l.web), device: p.device, name: p.name }
        })
        .collect()
}

#[derive(Serialize)]
pub struct Invitation {
    link: String,
    hosts: Vec<Ipv4Addr>,
    port: u16,
    code: String,
    until: u64,
}

/// A code to pair with, good for a few minutes and once, and until when.
pub fn new_code() -> Result<(String, u64), String> {
    let code: String = random(16)?.iter().map(|b| CODE_LETTERS[usize::from(b % 32)] as char).collect();
    let until = now_ms() + PAIRING_MS;
    *PAIRING.lock().map_err(|e| e.to_string())? = Some(Pairing { code: code.clone(), until });
    Ok((code, until))
}

/// Make a code for a phone to pair with, good for a few minutes.
#[tauri::command]
pub fn phone_invite() -> Result<Invitation, String> {
    let hosts = addresses();
    if hosts.is_empty() {
        return Err(crate::sys::worded("This Mac isn't on a network. Connect it to the Wi-Fi your phone is on, or to Tailscale, then try again."));
    }
    let (code, until) = new_code()?;
    let all: Vec<String> = hosts.iter().map(|ip| ip.to_string()).collect();
    Ok(Invitation { link: format!("george://pair?host={}&port={PORT}&code={code}", all.join(",")), hosts, port: PORT, code, until })
}

#[tauri::command]
pub fn phone_uninvite() {
    if let Ok(mut pairing) = PAIRING.lock() {
        *pairing = None;
    }
}

#[tauri::command]
pub fn phone_unpair(app: AppHandle, device: String) -> Result<(), String> {
    let mut phones = paired();
    phones.retain(|p| p.device != device);
    save(&phones)?;
    if let Some(link) = link(&device) {
        link.closed.store(true, SeqCst);
        link.stopped.store(now_ms(), SeqCst);
        let _ = app.emit("phone:stop", json!({ "device": device }));
        link.send(json!({ "t": "unpaired" }));
        link.send_close();
        if let Ok(mut links) = LINKS.lock() {
            links.retain(|l| l.device != device);
        }
    }
    let _ = app.emit("phone:state", ());
    Ok(())
}

/// Tell a phone something for its user: heard, status.
#[tauri::command]
pub fn phone_tell(device: String, message: Value) -> Result<(), String> {
    const ALLOWED: &[&str] = &["heard", "status", "made", "in", "chats", "chat", "language"];
    if !message["t"].as_str().is_some_and(|t| ALLOWED.contains(&t)) {
        return Err("not something to tell a phone".into());
    }
    link(&device).filter(|l| l.send(message)).map(|_| ()).ok_or_else(|| "The phone isn't connected.".into())
}

/// The reply to a request from a phone, with a voice if this Mac has a good one.
#[tauri::command]
pub async fn phone_answer(device: String, id: String, text: String, speech: String, voice: String) -> Result<(), String> {
    let wav = match voice.strip_prefix("blue:") {
        Some(name) if !speech.is_empty() => crate::tts::blue_wav(&speech, name).await.ok().map(|w| STANDARD.encode(w)),
        _ => None,
    };
    let mut message = json!({ "t": "answer", "id": id, "text": text });
    if let Some(wav) = wav {
        message["wav"] = json!(wav);
    }
    link(&device).filter(|l| l.send(message)).map(|_| ()).ok_or_else(|| "The phone isn't connected.".into())
}

/// An app that knows about this answers at once, if only to say it's asking its user.
const KNOWS_MS: Duration = Duration::from_secs(5);
/// The phone gives its user a minute.
const ALLOWS_MS: Duration = Duration::from_secs(70);

/// Ask a phone whether something wanted at this computer may be done on it. It's the
/// phone that decides, by a press on its own screen now or before. Says whether to go on:
/// not if it was called off meanwhile.
#[tauri::command]
pub async fn phone_begin(device: String, id: String, text: String, events: Channel<Value>) -> Result<bool, String> {
    let link = link(&device).ok_or("The phone isn't connected. Open George on it, and see that both are on the same Wi-Fi.")?;
    let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
    *link.begun.lock().map_err(|e| e.to_string())? = Some((id.clone(), tell));
    let text: String = text.chars().take(500).collect();
    let mut step = None;
    let answer = if link.send(json!({ "t": "begin", "id": id, "text": text })) {
        let mut patience = KNOWS_MS;
        loop {
            match tokio::time::timeout(patience, told.recv()).await {
                Ok(Some(said)) => match said["waiting"].as_str() {
                    Some(what) => {
                        patience = ALLOWS_MS;
                        let (name, detail) = if what == "unlock" { ("Unlock", "your phone, to begin") } else { ("Allow", "it on your phone's screen") };
                        if let Some(before) = step.replace(format!("{id}-{what}")) {
                            let _ = events.send(json!({ "type": "tool", "id": before, "status": "done" }));
                        }
                        let _ = events.send(json!({ "type": "tool", "id": step, "name": name, "detail": detail, "status": "running" }));
                    }
                    None if said["ok"] == true => break Ok(true),
                    None => {
                        let say = said["say"].as_str().unwrap_or_default();
                        break Err(if say.is_empty() { "The phone didn't allow it.".to_string() } else { say.to_string() });
                    }
                },
                // Called off here, or the phone went away.
                Ok(None) if phone_is(&link) => break Ok(false),
                Ok(None) => break Err("The phone went away.".into()),
                Err(_) if step.is_none() => break Err("The George app on the phone is too old for this. Update it, then try again.".into()),
                Err(_) => break Err("Nobody answered on the phone.".into()),
            }
        }
    } else {
        Err("The phone isn't connected.".into())
    };
    if let Some(step) = step {
        let _ = events.send(json!({ "type": "tool", "id": step, "status": if matches!(answer, Ok(true)) { "done" } else { "error" } }));
    }
    if let Ok(mut begun) = link.begun.lock() {
        if begun.as_ref().is_some_and(|(b, _)| *b == id) {
            *begun = None;
        }
    }
    match answer {
        Ok(true) => {
            if let Ok(mut request) = link.request.lock() {
                *request = id;
            }
        }
        // Whatever it still shows about it can go.
        _ => {
            link.send(json!({ "t": "done", "id": id }));
        }
    }
    answer
}

/// Whether this is still the phone's connection.
fn phone_is(link: &Arc<Link>) -> bool {
    LINKS.lock().is_ok_and(|l| l.iter().any(|l| Arc::ptr_eq(l, link)))
}

/// What was begun at this computer is over, or is called off.
#[tauri::command]
pub fn phone_end(device: String, id: String) {
    let Some(link) = link(&device) else { return };
    if let Ok(mut begun) = link.begun.lock() {
        if begun.as_ref().is_some_and(|(b, _)| *b == id) {
            *begun = None;
        }
    }
    link.send(json!({ "t": "done", "id": id }));
}

/// The Mac is working on a request from this phone, or (None) no longer is.
#[tauri::command]
pub fn phone_asking(device: Option<String>) {
    if let Ok(mut asking) = ASKING_FOR.lock() {
        *asking = device;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proofs_are_plain_hmac_sha256() {
        // RFC 4231, test case 2: the phone's side has to come out the same.
        let mac = proof(b"Jefe", "what do ya want for nothing?").unwrap();
        let hex: String = mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        assert!(proof(b"Jefe", "other").unwrap().verify_slice(&[0; 32]).is_err());
    }

    #[test]
    fn the_addresses_stay_the_same_from_one_look_to_the_next() {
        let first = addresses();
        for _ in 0..200 {
            assert_eq!(addresses(), first);
        }
    }

    #[test]
    fn only_tailnet_addresses_count() {
        assert!(on_tailnet(Ipv4Addr::new(100, 89, 55, 82)));
        for ip in [[100, 63, 0, 1], [100, 128, 0, 1], [192, 168, 1, 4], [127, 0, 0, 1]] {
            assert!(!on_tailnet(Ipv4Addr::from(ip)));
        }
    }

    /// The pairing code is one for the whole app, so the tests that use it take turns.
    static TAKING_TURNS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[test]
    fn a_code_works_once_and_not_for_long() {
        let _turn = TAKING_TURNS.blocking_lock();
        *PAIRING.lock().unwrap() = Some(Pairing { code: "ABCD2345EFGH6789".into(), until: now_ms() - 1 });
        assert!(take_in(b"ABCD2345EFGH6789", "x").is_err());
        // Another code was shown since: the one it proved no longer counts.
        *PAIRING.lock().unwrap() = Some(Pairing { code: "0000000000000000".into(), until: now_ms() + 1000 });
        assert!(take_in(b"ABCD2345EFGH6789", "x").is_err());
        *PAIRING.lock().unwrap() = None;
    }

    #[test]
    fn what_is_sealed_opens_once_in_order_and_unchanged() {
        let nonces = format!("{}:{}", STANDARD.encode([1u8; 32]), STANDARD.encode([2u8; 32]));
        let pair = || (Seal::new(&[0; 32], "mac", &nonces).unwrap(), Seal::new(&[0; 32], "mac", &nonces).unwrap());
        let (mut ours, mut theirs) = pair();
        let (one, two) = (ours.close(r#"{"t":"ready"}"#).unwrap().into_data(), ours.close(r#"{"t":"ready"}"#).unwrap().into_data());
        // The phone's side has to come out the same: PHONE.md has this too.
        let hex: String = one.iter().map(|b| format!("{b:02x}")).collect();
        assert!(include_str!("../../PHONE.md").contains(&hex), "PHONE.md should say {hex}");
        assert_ne!(one, two);
        assert_eq!(theirs.open(&one).unwrap()["t"], "ready");
        assert!(theirs.open(&one).is_none(), "opened twice");
        let (_, mut theirs) = pair();
        assert!(theirs.open(&two).is_none(), "opened out of order");
        let (_, mut theirs) = pair();
        let mut changed = one.to_vec();
        changed[3] ^= 1;
        assert!(theirs.open(&changed).is_none(), "opened though changed");
        assert!(Seal::new(&[0; 32], "phone", &nonces).unwrap().open(&one).is_none(), "one side's passed for the other's");
    }

    /// A door for the real Android app's code to knock on, for a minute:
    /// `cargo test -- --ignored --nocapture a_door_for_the_phone`, then in the app's project
    /// `REAL_MAC="george://pair?host=127.0.0.1&port=7439&code=ABCD2345EFGH6789" ./gradlew testDebugUnitTest --tests '*RealMacTest'`
    /// A connected phone, and what it's sent.
    fn a_link(device: &str) -> (Arc<Link>, tokio::sync::mpsc::UnboundedReceiver<Message>) {
        let (out, sent) = tokio::sync::mpsc::unbounded_channel();
        let link = Arc::new(Link {
            device: device.into(), name: "Test".into(), out,
            results: Mutex::default(), answers: Mutex::default(), next: AtomicU64::new(1), request: Mutex::default(), begun: Mutex::default(),
            touched: AtomicU64::new(0), stopped: AtomicU64::new(0), closed: Default::default(), web: false, watching: AtomicU64::new(0),
        });
        LINKS.lock().unwrap().push(link.clone());
        (link, sent)
    }

    #[tokio::test]
    async fn work_begun_here_waits_for_the_phone_to_allow_it() {
        let (link, mut sent) = a_link("begin-test");
        let (shown, steps) = mpsc::channel();
        let begin = |id: &str| {
            let shown = shown.clone();
            let events = Channel::new(move |body| {
                let tauri::ipc::InvokeResponseBody::Json(text) = body else { panic!() };
                let _ = shown.send(serde_json::from_str::<Value>(&text).unwrap());
                Ok(())
            });
            tokio::spawn(phone_begin("begin-test".into(), id.into(), "open the camera".into(), events))
        };
        let say = |message: Value| link.begun.lock().unwrap().as_ref().unwrap().1.send(message).unwrap();
        let mut told = async || -> Value { serde_json::from_str(sent.recv().await.unwrap().to_text().unwrap()).unwrap() };

        // Asked, then allowed: commands from here on are for this request.
        let asked = begin("b1");
        assert_eq!(told().await, json!({ "t": "begin", "id": "b1", "text": "open the camera" }));
        say(json!({ "t": "begun", "id": "b1", "waiting": "allow" }));
        assert_eq!(*link.request.lock().unwrap(), "");
        say(json!({ "t": "begun", "id": "b1", "ok": true }));
        assert_eq!(asked.await.unwrap(), Ok(true));
        assert_eq!(*link.request.lock().unwrap(), "b1");
        assert_eq!([steps.recv().unwrap()["status"].clone(), steps.recv().unwrap()["status"].clone()], ["running", "done"]);

        // Refused, in the phone's words, and the phone is told it's over.
        let asked = begin("b2");
        told().await;
        say(json!({ "t": "begun", "id": "b2", "ok": false, "why": "refused", "say": "Not now" }));
        assert_eq!(asked.await.unwrap(), Err("Not now".into()));
        assert_eq!(told().await, json!({ "t": "done", "id": "b2" }));
        assert_eq!(*link.request.lock().unwrap(), "b1");

        // Called off here while the phone was still asking.
        let asked = begin("b3");
        told().await;
        phone_end("begin-test".into(), "b3".into());
        assert_eq!(asked.await.unwrap(), Ok(false));
        assert_eq!(*link.request.lock().unwrap(), "b1");
        LINKS.lock().unwrap().retain(|l| l.device != "begin-test");
    }

    #[tokio::test]
    #[ignore]
    async fn a_door_for_the_phone() {
        let _turn = TAKING_TURNS.lock().await;
        let home = std::env::temp_dir().join(format!("george-door-{}", std::process::id()));
        for place in ["HOME", "USERPROFILE", "APPDATA"] {
            std::env::set_var(place, &home);
        }
        std::fs::create_dir_all(data_dir()).unwrap();
        *PAIRING.lock().unwrap() = Some(Pairing { code: "ABCD2345EFGH6789".into(), until: now_ms() + 60_000 });
        let listener = TcpListener::bind("127.0.0.1:7439").await.unwrap();
        let until = tokio::time::Instant::now() + Duration::from_secs(60);
        while let Ok(Ok((stream, _))) = tokio::time::timeout_at(until, listener.accept()).await {
            let who = greet(stream, true).await.map(|(socket, _, phone, _)| {
                std::mem::forget(socket);
                phone.name
            });
            println!("let in: {who:?}, paired: {:?}", paired().iter().map(|p| p.name.clone()).collect::<Vec<_>>());
            if who.is_some() {
                break;
            }
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The whole way in, over a real socket: pairing with the code, the code being spent,
    /// proving the key on both sides, and what happens to whoever can't.
    #[tokio::test]
    async fn a_phone_gets_in_only_with_the_code_and_then_the_key() {
        let _turn = TAKING_TURNS.lock().await;
        let home = std::env::temp_dir().join(format!("george-phone-test-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        for place in ["HOME", "USERPROFILE", "APPDATA"] {
            std::env::set_var(place, &home);
        }
        std::fs::create_dir_all(data_dir()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}/phone", listener.local_addr().unwrap());
        // Each visit is one connection, said to from the phone's side, and what George made of it.
        macro_rules! visit {
            (|$socket:ident| $talk:block) => {{
                let server = async { greet(listener.accept().await.unwrap().0, true).await.map(|(_, _, phone, _)| phone.name) };
                let phone = async {
                    let (mut $socket, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
                    $talk
                };
                tokio::join!(server, phone)
            }};
        }
        async fn say<S>(socket: &mut S, message: Value)
        where
            S: futures_util::Sink<Message> + Unpin,
            S::Error: std::fmt::Debug,
        {
            socket.send(Message::text(message.to_string())).await.unwrap();
        }
        async fn next<S>(socket: &mut S) -> Option<Value>
        where
            S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
        {
            match socket.next().await {
                Some(Ok(Message::Text(text))) => serde_json::from_str(&text).ok(),
                _ => None,
            }
        }
        /// The phone's side of the way in. None if the Mac wouldn't have it.
        async fn way_in<S>(socket: &mut S, device: &str, key: &[u8]) -> Result<Seals, Value>
        where
            S: futures_util::Sink<Message> + futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
            <S as futures_util::Sink<Message>>::Error: std::fmt::Debug,
        {
            let sign = |key: &[u8], text: String| STANDARD.encode(proof(key, &text).unwrap().finalize().into_bytes());
            let nonce = STANDARD.encode(random(32).unwrap());
            say(socket, json!({ "t": "hello", "v": 2, "device": device, "nonce": nonce })).await;
            let challenge = next(socket).await.unwrap_or_default();
            if challenge["t"] != "challenge" {
                return Err(challenge);
            }
            let nonces = format!("{nonce}:{}", challenge["nonce"].as_str().unwrap());
            if challenge["proof"] != sign(key, format!("mac:{nonces}")) {
                // A phone would leave here. This one goes on, to see that it gets nowhere.
                say(socket, json!({ "t": "proof", "proof": sign(key, format!("phone:{nonces}")) })).await;
                return Err(next(socket).await.unwrap_or_default());
            }
            say(socket, json!({ "t": "proof", "proof": sign(key, format!("phone:{nonces}")) })).await;
            Ok(Seals { ours: Seal::new(key, "mac", &nonces).unwrap(), theirs: Seal::new(key, "phone", &nonces).unwrap() })
        }
        async fn opened<S>(socket: &mut S, seals: &mut Seals) -> Option<Value>
        where
            S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
        {
            match socket.next().await {
                Some(Ok(Message::Binary(sealed))) => seals.ours.open(&sealed),
                _ => None,
            }
        }
        let code = "ABCD2345EFGH6789";
        let invite = || *PAIRING.lock().unwrap() = Some(Pairing { code: code.into(), until: now_ms() + 60_000 });
        invite();
        let (_, wrong) = visit!(|s| { way_in(&mut s, "new", b"0000000000000000").await.err() });
        assert_eq!(wrong, Some(Value::Null));
        let (_, paired) = visit!(|s| {
            let mut seals = way_in(&mut s, "new", code.as_bytes()).await.ok().unwrap();
            let ask = seals.theirs.close(&json!({ "t": "pair", "name": "Galaxy" }).to_string()).unwrap();
            s.send(ask).await.unwrap();
            opened(&mut s, &mut seals).await
        });
        let paired = paired.unwrap();
        assert_eq!(paired["t"], "paired");
        let (_, again) = visit!(|s| { way_in(&mut s, "new", code.as_bytes()).await.err() });
        assert_eq!(again.unwrap()["t"], "refused");

        let (device, key) = (paired["device"].as_str().unwrap().to_string(), STANDARD.decode(paired["key"].as_str().unwrap()).unwrap());
        let (who, ready) = visit!(|s| {
            let mut seals = way_in(&mut s, &device, &key).await.ok().unwrap();
            opened(&mut s, &mut seals).await
        });
        assert_eq!((who.as_deref(), &ready.unwrap()["t"]), (Some("Galaxy"), &json!("ready")));
        let (who, _) = visit!(|s| { way_in(&mut s, &device, &[0; 32]).await.err() });
        assert!(who.is_none());
        let (_, stranger) = visit!(|s| { way_in(&mut s, "0011223344556677", &key).await.err() });
        assert_eq!(stranger.unwrap()["t"], "unpaired");
        // The first version of the app, and one that talks before it's let in.
        let (who, old) = visit!(|s| { say(&mut s, json!({ "t": "hello", "v": 1, "device": device, "nonce": "x" })).await; next(&mut s).await });
        assert_eq!((who, &old.unwrap()["t"]), (None, &json!("refused")));
        let (who, _) = visit!(|s| { say(&mut s, json!({ "t": "audio", "wav": "" })).await; });
        assert!(who.is_none());
        std::fs::remove_dir_all(&home).unwrap();
    }
}

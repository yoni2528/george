//! George in a phone's browser, over Tailscale only. A small web app (pwa.html) is served
//! to this Mac alone, on 127.0.0.1; `tailscale serve` hands it on over HTTPS to the
//! devices on the user's own tailnet, and nowhere else. The web app talks to George the
//! way the Android app does (PHONE.md): it pairs with a code, and everything after that is
//! sealed. It has no hands on the phone: it listens, talks, shows the chats and a picture
//! of this Mac's screen, and asks for work on the Mac.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Where the web app is served, on this Mac only.
pub const PORT: u16 = 7431;
/// The HTTPS port Tailscale serves it on, on this Mac's tailnet name.
pub const HTTPS_PORT: u16 = 7443;

/// This Mac on the tailnet: its name, and the login of the user it belongs to.
#[derive(Clone, Default)]
struct Tailnet {
    /// e.g. "my-mac.tail1234.ts.net", without the dot at the end.
    name: String,
    owner: String,
}

static TAILNET: Mutex<Option<Tailnet>> = Mutex::new(None);

/// Tailscale's command line, wherever it's installed.
fn tailscale() -> Option<std::path::PathBuf> {
    let known: &[&str] = if cfg!(windows) {
        &[r"C:\Program Files\Tailscale\tailscale.exe"]
    } else {
        &["/usr/local/bin/tailscale", "/opt/homebrew/bin/tailscale", "/Applications/Tailscale.app/Contents/MacOS/Tailscale"]
    };
    known.iter().map(std::path::PathBuf::from).find(|p| p.exists()).or_else(|| crate::detect::find_tool("tailscale"))
}

fn run(args: &[&str]) -> Result<String, String> {
    let tool = tailscale().ok_or_else(|| crate::sys::worded("Tailscale isn't installed on this Mac. Get it from tailscale.com, sign in, and try again."))?;
    let out = crate::sys::command(tool).args(args).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(text)
    } else {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if why.is_empty() { text.trim().to_string() } else { why })
    }
}

/// Ask Tailscale who this Mac is, and keep it.
fn look_up() -> Result<Tailnet, String> {
    let status: Value = serde_json::from_str(&run(&["status", "--json"])?).map_err(|e| e.to_string())?;
    if status["BackendState"] != "Running" {
        return Err(crate::sys::worded("Tailscale isn't connected on this Mac. Open it and sign in."));
    }
    let name = status["Self"]["DNSName"].as_str().unwrap_or_default().trim_end_matches('.').to_string();
    if name.is_empty() {
        return Err(crate::sys::worded("This Mac has no name on the tailnet. Turn on MagicDNS in Tailscale's admin console."));
    }
    if !status["CertDomains"].as_array().is_some_and(|d| d.iter().any(|d| d.as_str() == Some(name.as_str()))) {
        return Err(crate::sys::worded("Tailscale can't give this Mac an HTTPS certificate yet. Turn on HTTPS Certificates in Tailscale's admin console, under DNS."));
    }
    let user = status["Self"]["UserID"].to_string();
    let owner = status["User"][&user]["LoginName"].as_str().unwrap_or_default().to_string();
    let found = Tailnet { name, owner };
    if let Ok(mut known) = TAILNET.lock() {
        *known = Some(found.clone());
    }
    Ok(found)
}

fn known() -> Option<Tailnet> {
    if let Some(found) = TAILNET.lock().ok().and_then(|t| t.clone()) {
        return Some(found);
    }
    look_up().ok()
}

/// The web app's address on the tailnet.
fn address(tailnet: &Tailnet) -> String {
    format!("https://{}:{HTTPS_PORT}", tailnet.name)
}

/// Whether a connection from a browser may come in: only through `tailscale serve` (so
/// from this Mac itself), from the web app's own page, and from the Mac owner's devices.
pub fn lets_in(from_here: bool, origin: Option<&str>, login: Option<&str>) -> bool {
    let Some(tailnet) = known() else { return false };
    from_here && origin == Some(address(&tailnet).as_str()) && (tailnet.owner.is_empty() || login == Some(tailnet.owner.as_str()))
}

#[derive(Serialize)]
pub struct WebState {
    on: bool,
    url: String,
    /// Why it can't be turned on, when it can't.
    problem: String,
}

/// Whether Tailscale is serving the web app now, and where.
#[tauri::command]
pub async fn web_state() -> WebState {
    tauri::async_runtime::spawn_blocking(|| {
        let tailnet = match look_up() {
            Ok(t) => t,
            Err(problem) => return WebState { on: false, url: String::new(), problem },
        };
        let served = run(&["serve", "status", "--json"]).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or_default();
        let key = format!("{}:{HTTPS_PORT}", tailnet.name);
        let on = served["Web"][&key]["Handlers"]["/"]["Proxy"].as_str().is_some_and(|p| p.ends_with(&format!(":{PORT}")));
        WebState { on, url: address(&tailnet), problem: String::new() }
    })
    .await
    .unwrap_or(WebState { on: false, url: String::new(), problem: "couldn't ask Tailscale".into() })
}

/// Have Tailscale serve the web app on the tailnet, or stop.
#[tauri::command]
pub async fn web_serve(on: bool) -> Result<WebState, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let https = format!("--https={HTTPS_PORT}");
        if !on {
            return run(&["serve", &https, "off"]).map(|_| ());
        }
        look_up()?;
        // Two paths under one address: the page, and the socket the page talks through.
        run(&["serve", "--bg", "--yes", &https, "--set-path=/phone", &format!("http://127.0.0.1:{}/phone", crate::phone::PORT)])
            .or_else(|_| run(&["serve", "--bg", &https, "--set-path=/phone", &format!("http://127.0.0.1:{}/phone", crate::phone::PORT)]))?;
        run(&["serve", "--bg", "--yes", &https, "--set-path=/", &format!("http://127.0.0.1:{PORT}")])
            .or_else(|_| run(&["serve", "--bg", &https, "--set-path=/", &format!("http://127.0.0.1:{PORT}")]))?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;
    crate::note(&format!("web: {}", if on { "served on the tailnet" } else { "no longer served" }));
    Ok(web_state().await)
}

#[derive(Serialize)]
pub struct WebInvitation {
    /// The web app's address with the code in it, for the phone's camera.
    link: String,
    code: String,
    until: u64,
}

/// A code for a browser to pair with, in a link to the web app.
#[tauri::command]
pub async fn web_invite() -> Result<WebInvitation, String> {
    let tailnet = tauri::async_runtime::spawn_blocking(look_up).await.map_err(|e| e.to_string())??;
    let (code, until) = crate::phone::new_code()?;
    // After the #, so it never leaves the phone in a request.
    Ok(WebInvitation { link: format!("{}/#pair={code}", address(&tailnet)), code, until })
}

/// Serve the web app's files to this Mac alone. Tailscale is what passes them on.
pub fn serve(app: AppHandle) {
    // Known before the first browser knocks, so letting it in doesn't wait on Tailscale.
    tauri::async_runtime::spawn_blocking(|| drop(look_up()));
    tauri::async_runtime::spawn(async move {
        let listener = loop {
            match TcpListener::bind(("127.0.0.1", PORT)).await {
                Ok(listener) => break listener,
                Err(e) => {
                    crate::note(&format!("web: can't listen: {e}"));
                    tokio::time::sleep(Duration::from_secs(30)).await;
                }
            }
        };
        loop {
            let Ok((stream, _)) = listener.accept().await else { continue };
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = tokio::time::timeout(Duration::from_secs(15), answer(app, stream)).await;
            });
        }
    });
}

async fn answer(app: AppHandle, mut stream: tokio::net::TcpStream) -> std::io::Result<()> {
    let mut asked = Vec::with_capacity(2048);
    let mut buf = [0u8; 2048];
    while !asked.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut buf).await?;
        if n == 0 || asked.len() > 16 * 1024 {
            return Ok(());
        }
        asked.extend_from_slice(&buf[..n]);
    }
    let text = String::from_utf8_lossy(&asked);
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let header = |name: &str| {
        text.split("\r\n").skip(1).find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string()))
    };
    let mut parts = first.split(' ');
    let (method, path) = (parts.next().unwrap_or_default(), parts.next().unwrap_or("/"));
    let path = path.split(['?', '#']).next().unwrap_or("/");

    let reply = |status: &str, kind: &str, cache: &str, body: &[u8], host: &str| {
        let mut head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: {cache}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nPermissions-Policy: camera=(), geolocation=()\r\nConnection: close\r\n",
            body.len()
        );
        if kind.starts_with("text/html") {
            head.push_str(&format!(
                "Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' wss://{host}; worker-src 'self'; manifest-src 'self'; frame-ancestors 'none'; base-uri 'none'\r\n"
            ));
        }
        let mut out = head.into_bytes();
        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(body);
        out
    };

    // Only the owner's own devices, as Tailscale tells who they are.
    let tailnet = tauri::async_runtime::spawn_blocking(known).await.ok().flatten();
    let login = header("Tailscale-User-Login");
    let allowed = tailnet.as_ref().is_some_and(|t| t.owner.is_empty() || login.as_deref() == Some(t.owner.as_str()));
    let host = tailnet.as_ref().map(|t| format!("{}:{HTTPS_PORT}", t.name)).unwrap_or_default();
    let out = if !allowed {
        reply("403 Forbidden", "text/plain; charset=utf-8", "no-store", b"This George belongs to someone else on the tailnet.", &host)
    } else if method != "GET" && method != "HEAD" {
        reply("405 Method Not Allowed", "text/plain; charset=utf-8", "no-store", b"", &host)
    } else {
        // The main window's page means nothing in a browser.
        let wanted = match path {
            "/" | "/index.html" => "pwa.html".to_string(),
            p => p.trim_start_matches('/').to_string(),
        };
        match (!wanted.contains("..")).then(|| app.asset_resolver().get(wanted.clone())).flatten() {
            Some(asset) => {
                let kind = if wanted.ends_with(".webmanifest") { "application/manifest+json".to_string() } else { asset.mime_type().to_string() };
                // Built files carry their hash in their names; the rest may change any time.
                let cache = if wanted.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
                let body = if method == "HEAD" { &[][..] } else { asset.bytes() };
                reply("200 OK", &kind, cache, body, &host)
            }
            None => reply("404 Not Found", "text/plain; charset=utf-8", "no-store", b"Not here.", &host),
        }
    };
    stream.write_all(&out).await?;
    stream.shutdown().await
}

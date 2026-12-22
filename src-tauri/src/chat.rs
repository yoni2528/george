//! A chat turn. The agent (Claude Code, Codex, or one in acp.rs) is kept running per conversation, so a
//! message costs only the model's time, not the seconds it takes to start up.
//! What they say and do reaches the window in one shared shape.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

use crate::acp::{self, AcpReader, Cli, Pipe};
use crate::sys::{self, stop_group};
use crate::detect::{about, data_dir, find_tool, home_dir, tools_path};

/// How many agents stay running at once; the one unused longest makes way.
const KEEP_ALIVE: usize = 4;

/// How a turn ended, as its agent's reader saw it.
enum End {
    Finished,
    /// The agent's process went away mid-turn.
    Died,
}

enum Reader {
    Claude(ClaudeReader),
    Codex(CodexReader),
    Acp(AcpReader),
}

/// Where the turn in progress sends what happens.
struct Sink {
    events: Channel<Value>,
    done: Sender<End>,
    reader: Reader,
}

/// An agent kept running for one conversation.
struct Live {
    child: Child,
    stdin: Pipe,
    /// What it was started with; a change means starting another.
    signature: String,
    sink: Arc<Mutex<Option<Sink>>>,
    used: Instant,
    /// When it was started.
    born: Instant,
    /// Its own id for the conversation, for those that open one at the start.
    thread: String,
    next_id: u64,
    /// Tells it from one started later for the same conversation.
    serial: u64,
    /// When it last said anything, and the last of what it complained about on stderr.
    heard: Arc<AtomicU64>,
    complaint: Complaint,
    /// Cursor ACP has no system-prompt parameter, so its first prompt carries George's instructions.
    need_instructions: bool,
}

pub(crate) type Complaint = Arc<Mutex<Vec<String>>>;
static SERIAL: AtomicU64 = AtomicU64::new(1);
/// What an agent told to pick up a conversation it no longer has is answered with.
pub(crate) const LOST: &str = "session-lost";

impl Live {
    fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn say(&self, message: &Value) -> Result<(), String> {
        write_line(&mut *self.stdin.lock().map_err(|e| e.to_string())?, message)
    }

    fn end(mut self) {
        // Some work through a server of their own, which outlives the process: told to
        // stop first, so that what it's running stops too.
        let busy = self.sink.lock().is_ok_and(|s| s.as_ref().is_some_and(|s| matches!(s.reader, Reader::Acp(_))));
        if busy && self.say(&json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": self.thread } })).is_ok() {
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(50));
                if self.sink.lock().is_ok_and(|s| s.is_none()) {
                    break;
                }
            }
        }
        stop_group(self.child.id());
        let _ = self.child.wait();
    }
}

/// The agents kept running, and the turns in flight.
#[derive(Default)]
pub struct Turns {
    /// Turn id → the agent it runs on.
    running: Mutex<HashMap<String, String>>,
    /// "conversation:harness" → its agent.
    live: Mutex<HashMap<String, Live>>,
}

impl Turns {
    pub fn stop_all(&self) {
        if let Ok(mut live) = self.live.lock() {
            for (_, agent) in live.drain() {
                agent.end();
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    id: String,
    /// The conversation it belongs to: its agent is kept for the next message.
    conversation: String,
    /// "claude", "codex", "grok", "gemini", "opencode" or "cursor".
    harness: String,
    text: String,
    /// The harness's own id for this conversation, once it has one.
    session: Option<String>,
    /// Extra instructions on top of the harness's own.
    instructions: String,
    /// A model name, or empty for the harness default.
    model: String,
    /// How hard to think, e.g. "low" or "high"; empty for the harness default.
    effort: String,
    /// Act without asking: no sandbox and no approvals.
    full_access: bool,
    /// Folder to work in; empty for the home folder.
    cwd: String,
    /// It may operate other apps: give it the session that shows its cursor.
    desktop: bool,
}

impl Turn {
    fn codex(&self) -> bool {
        self.harness == "codex"
    }

    fn cwd(&self) -> String {
        if self.cwd.is_empty() { home_dir() } else { self.cwd.clone() }
    }

    /// Everything fixed when the agent starts. Codex takes its model and effort with each
    /// message; the others when they start.
    fn signature(&self) -> String {
        let per_start = if self.codex() { String::new() } else { format!("{}|{}", self.model, self.effort) };
        format!("{per_start}|{}|{}|{}|{}", self.full_access, self.desktop, self.cwd, self.instructions)
    }
}

fn spawn(mut cmd: Command, turn: &Turn) -> Result<(Child, ChildStdin, BufReader<ChildStdout>), String> {
    let mut child = sys::own_group(&mut cmd)
        .current_dir(turn.cwd())
        .env("PATH", tools_path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn't start {}: {e}", about(&turn.harness).name))?;
    let stdin = child.stdin.take().ok_or("no way to talk to the agent")?;
    let stdout = BufReader::new(child.stdout.take().ok_or("no way to hear the agent")?);
    Ok((child, stdin, stdout))
}

/// Keep the last lines an agent wrote to stderr: when it won't start, they say why.
pub(crate) fn listen_for_complaints(child: &mut Child) -> Complaint {
    let complaint = Complaint::default();
    if let Some(stderr) = child.stderr.take() {
        let lines = complaint.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Ok(mut lines) = lines.lock() {
                    if lines.len() >= 8 {
                        lines.remove(0);
                    }
                    lines.push(line.chars().take(400).collect());
                }
            }
        });
    }
    complaint
}

/// An agent's own error as something to act on. Its words are for people at a terminal.
pub(crate) fn explain(harness: &str, error: &str) -> String {
    let said = error.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| said.contains(w));
    let who = about(harness);
    let (name, command) = (who.name, who.sign_in);
    // Before the sign-in below: with a key of the user's own, signing in isn't the cure.
    if harness == "claude" && any(&["invalid api key", "invalid x-api-key", "credit balance is too low"]) {
        return format!("Anthropic didn't take the API key George has. Change or remove it in Settings, Assistant. ({})", error.trim());
    }
    if harness == "cursor" && any(&["invalid api key", "api key is invalid", "unauthorized user api key"]) {
        return format!("Cursor didn't take the API key George has. Change or remove it in Settings, Assistant. ({})", error.trim());
    }
    if any(&["not logged in", "/login", "no_credential", "not authenticated", "authentication required", "auth_required", "unauthorized", "401", "token has expired", "token expired", "refresh token", "log in again", "sign in again"]) {
        return crate::sys::worded(&format!("{name} isn't signed in on this Mac. Open Terminal, run `{command}` and sign in. Then send the message again."));
    }
    if any(&["unknown option", "unexpected argument", "unrecognized subcommand", "unrecognized option", "unknown argument"]) {
        let update = who.update;
        return crate::sys::worded(&format!("This version of {name} is too old for George. Open Terminal and run `{update}`, then quit George and open it again."));
    }
    if any(&["model is not supported", "model_not_found", "does not exist or you do not have access", "not have access to", "requires a newer version", "invalid model"]) {
        return format!("Your account can't use the model that's picked. Choose Default, or another one, by the message box. ({})", error.trim());
    }
    error.trim().to_string()
}

/// Claude Code, taking messages on stdin for as long as it's left running.
fn start_claude(turn: &Turn) -> Result<(Child, ChildStdin, BufReader<ChildStdout>, String), String> {
    let binary = find_tool("claude").ok_or_else(|| "Claude Code isn't installed.".to_string())?;
    let mut cmd = sys::command(binary);
    // The user's own API key, if they gave George one: used instead of its sign-in.
    crate::keys::give(&mut cmd, "claude");
    cmd.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--replay-user-messages"]);
    if let Some(session) = turn.session.as_deref().filter(|s| !s.is_empty()) {
        cmd.args(["--resume", session]);
    }
    if !turn.instructions.is_empty() {
        cmd.args(["--append-system-prompt", &turn.instructions]);
    }
    if !turn.model.is_empty() {
        cmd.args(["--model", &turn.model]);
    }
    if !turn.effort.is_empty() {
        cmd.args(["--effort", &turn.effort]);
    }
    // Nobody is there to answer a permission prompt in a headless run: either it may
    // act freely, or it may edit files and anything riskier is refused.
    cmd.args(["--permission-mode", if turn.full_access { "bypassPermissions" } else { "acceptEdits" }]);
    if !turn.full_access {
        cmd.args(["--settings", &limits().to_string()]);
    }
    let (child, stdin, stdout) = spawn(cmd, turn)?;
    Ok((child, stdin, stdout, String::new()))
}

/// Read an agent's lines until the answer to request `id`.
fn answer_to(stdout: &mut BufReader<ChildStdout>, id: u64) -> Result<Value, String> {
    let mut line = String::new();
    loop {
        line.clear();
        if stdout.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Err("It stopped while starting up.".into());
        }
        let Ok(value) = serde_json::from_str::<Value>(&line) else { continue };
        if value["id"].as_u64() == Some(id) && value.get("method").is_none() {
            return match value.get("error") {
                Some(error) => Err(acp::error_text(error)),
                None => Ok(value["result"].clone()),
            };
        }
    }
}

pub(crate) fn write_line(stdin: &mut ChildStdin, value: &Value) -> Result<(), String> {
    writeln!(stdin, "{value}").and_then(|()| stdin.flush()).map_err(|_| "The agent isn't running any more.".to_string())
}

/// Where files make programs run by themselves. Without full access the agent may edit
/// the user's files, but not these: it would be full access by another door.
const OFF_LIMITS: &[&str] = &["AppData", "Library", "Applications", "bin", ".local", ".config", ".ssh", ".claude", ".codex", ".cursor", ".george/bin", ".git-hooks"];

fn limits() -> Value {
    let mut deny: Vec<String> = OFF_LIMITS.iter().map(|dir| format!("Edit(~/{dir}/**)")).collect();
    // Files that run when a shell or a tool starts. By name: "~/.*" would take in folders
    // such as ~/.george with everything in them.
    deny.extend([".zshrc", ".zshenv", ".zprofile", ".zlogin", ".bashrc", ".bash_profile", ".bash_login", ".profile", ".inputrc", ".gitconfig", ".npmrc", ".vimrc"].map(|f| format!("Edit(~/{f})")));
    json!({ "permissions": { "deny": deny } })
}

/// A starting agent should answer at once. One that hangs is ended, which ends the waiting
/// for it; set what's returned once it has answered.
fn give_up_on_hanging(child: &Child) -> Arc<AtomicBool> {
    let opened_in_time = Arc::new(AtomicBool::new(false));
    let (done, pid) = (opened_in_time.clone(), child.id());
    std::thread::spawn(move || {
        for _ in 0..90 {
            std::thread::sleep(Duration::from_millis(500));
            if done.load(SeqCst) {
                return;
            }
        }
        stop_group(pid);
    });
    opened_in_time
}

/// Grok, Gemini, OpenCode or Cursor CLI, with this conversation's session open.
fn start_acp(cli: Cli, turn: &Turn) -> Result<(Child, ChildStdin, BufReader<ChildStdout>, String), String> {
    let cwd = turn.cwd();
    let opening = acp::Opening {
        cwd: &cwd,
        instructions: &turn.instructions,
        model: &turn.model,
        effort: &turn.effort,
        session: turn.session.as_deref(),
        live: false,
        full_access: turn.full_access,
    };
    let (mut child, mut stdin, mut stdout) = spawn(acp::command(cli, &opening)?, turn)?;
    let opened_in_time = give_up_on_hanging(&child);
    let mut id = 0;
    let mut call = |method: &str, params: Value| {
        id += 1;
        write_line(&mut stdin, &json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        answer_to(&mut stdout, id)
    };
    let opened = acp::initialize(cli, &mut call).and_then(|_| acp::begin(cli, &mut call, &opening));
    opened_in_time.store(true, SeqCst);
    match opened {
        Ok(session) => Ok((child, stdin, stdout, session)),
        Err(e) => {
            stop_group(child.id());
            let _ = child.wait();
            Err(e)
        }
    }
}

/// Codex's app server, with this conversation's thread open: resumed if it has one.
fn start_codex(turn: &Turn) -> Result<(Child, ChildStdin, BufReader<ChildStdout>, String), String> {
    let binary = find_tool("codex").ok_or_else(|| "Codex isn't installed.".to_string())?;
    let mut cmd = sys::command(binary);
    crate::keys::give(&mut cmd, "codex");
    cmd.arg("app-server");
    let (mut child, mut stdin, mut stdout) = spawn(cmd, turn)?;
    let opened_in_time = give_up_on_hanging(&child);
    let opened = (|| {
        write_line(
            &mut stdin,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                     "params": { "clientInfo": { "name": "george", "title": "George", "version": env!("CARGO_PKG_VERSION") } } }),
        )?;
        answer_to(&mut stdout, 1)?;
        write_line(&mut stdin, &json!({ "jsonrpc": "2.0", "method": "initialized" }))?;
        let mut params = json!({
            "cwd": turn.cwd(),
            "approvalPolicy": "never",
            "sandbox": if turn.full_access { "danger-full-access" } else { "workspace-write" },
        });
        if !turn.full_access {
            // It may write in its working folder: one of its own, and the usual places for
            // files, rather than the whole home folder with everything that runs from it.
            let own = data_dir().join("work");
            std::fs::create_dir_all(&own).map_err(|e| e.to_string())?;
            params["cwd"] = json!(own);
            let home = home_dir();
            #[cfg(not(windows))]
            let roots: Vec<String> = ["Desktop", "Documents", "Downloads", "Pictures", "Movies", "Music", ".george/routines"].iter().map(|d| format!("{home}/{d}")).collect();
            // On a PC they're asked for: OneDrive moves some of them, and people move the rest.
            #[cfg(windows)]
            let roots: Vec<String> = crate::win::own_folders().into_iter().chain([format!("{home}/.george/routines")]).collect();
            params["config"] = json!({ "sandbox_workspace_write.writable_roots": roots });
        }
        if !turn.instructions.is_empty() {
            params["developerInstructions"] = json!(turn.instructions);
        }
        // Pick the conversation up where it was; if Codex no longer has it, start anew.
        if let Some(session) = turn.session.as_deref().filter(|s| !s.is_empty()) {
            let mut resume = params.clone();
            resume["threadId"] = json!(session);
            write_line(&mut stdin, &json!({ "jsonrpc": "2.0", "id": 2, "method": "thread/resume", "params": resume }))?;
            if answer_to(&mut stdout, 2).is_ok() {
                return Ok(session.to_string());
            }
        }
        write_line(&mut stdin, &json!({ "jsonrpc": "2.0", "id": 3, "method": "thread/start", "params": params }))?;
        let started = answer_to(&mut stdout, 3)?;
        started["thread"]["id"].as_str().map(str::to_string).ok_or_else(|| "Codex didn't open a conversation.".to_string())
    })();
    opened_in_time.store(true, SeqCst);
    match opened {
        Ok(thread) => Ok((child, stdin, stdout, thread)),
        Err(e) => {
            stop_group(child.id());
            let _ = child.wait();
            Err(e)
        }
    }
}

/// Follow an agent's output for as long as it runs, handing each line to whichever
/// turn is in progress.
fn follow(stdout: BufReader<ChildStdout>, sink: Arc<Mutex<Option<Sink>>>, heard: Arc<AtomicU64>) {
    std::thread::spawn(move || {
        for line in stdout.lines().map_while(Result::ok) {
            heard.store(crate::now_ms(), SeqCst);
            let Ok(value) = serde_json::from_str::<Value>(&line) else { continue };
            let Ok(mut slot) = sink.lock() else { break };
            let Some(turn) = slot.as_mut() else { continue };
            let events = turn.events.clone();
            let send = |mut event: Value| {
                // Timed here: a window in the background may hear of it late.
                event["at"] = json!(crate::now_ms());
                let _ = events.send(event);
            };
            let over = match &mut turn.reader {
                Reader::Claude(reader) => reader.read(&value, &send),
                Reader::Codex(reader) => reader.read(&value, &send),
                Reader::Acp(reader) => reader.read(&value, &send),
            };
            if over {
                if let Some(turn) = slot.take() {
                    let _ = turn.done.send(End::Finished);
                }
            }
        }
        if let Ok(mut slot) = sink.lock() {
            if let Some(turn) = slot.take() {
                let _ = turn.done.send(End::Died);
            }
        }
    });
}

/// One line of what a tool is doing, from its input.
fn claude_tool_detail(name: &str, input: &Value) -> String {
    let field = |key: &str| input.get(key).and_then(Value::as_str).map(str::to_string);
    let picked = match name {
        "Bash" => field("command"),
        "Read" | "Edit" | "Write" | "NotebookEdit" => field("file_path"),
        "Grep" | "Glob" => field("pattern"),
        "WebSearch" => field("query"),
        "WebFetch" => field("url"),
        "Task" | "Agent" => field("description"),
        _ => None,
    };
    picked
        .or_else(|| input.as_object().and_then(|o| o.values().find_map(Value::as_str).map(str::to_string)))
        .unwrap_or_default()
}

/// What a Claude turn used, as its `result` tells it: new to the model, read back from
/// its cache, and written.
pub(crate) fn claude_usage(result: &Value) -> Value {
    let count = |k: &str| result["usage"][k].as_u64().unwrap_or(0);
    json!({ "type": "usage", "fresh": count("input_tokens") + count("cache_creation_input_tokens"),
            "reused": count("cache_read_input_tokens"), "written": count("output_tokens") })
}

/// The same for one of Codex's calls to the model, from `thread/tokenUsage/updated`.
pub(crate) fn codex_usage(params: &Value) -> Value {
    let count = |k: &str| params["tokenUsage"]["last"][k].as_u64().unwrap_or(0);
    let reused = count("cachedInputTokens");
    json!({ "type": "usage", "fresh": count("inputTokens").saturating_sub(reused), "reused": reused, "written": count("outputTokens") })
}

/// Reads Claude Code's stream-json into chat events.
#[derive(Default)]
struct ClaudeReader {
    announced: bool,
    wrote_text: bool,
    /// Messages it has been given and hasn't taken up yet. One added while it was already
    /// writing gets an answer of its own afterwards, so the turn isn't over before that.
    owed: usize,
}

impl ClaudeReader {
    /// Says whether the turn is over.
    fn read(&mut self, line: &Value, send: &dyn Fn(Value)) -> bool {
        if !self.announced {
            if let Some(id) = line.get("session_id").and_then(Value::as_str) {
                self.announced = true;
                send(json!({ "type": "session", "id": id }));
            }
        }
        // What a subagent says and does stays inside its own tool call.
        if line.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) {
            return false;
        }
        match line.get("type").and_then(Value::as_str).unwrap_or_default() {
            "stream_event" => {
                let event = &line["event"];
                match event["type"].as_str().unwrap_or_default() {
                    "content_block_start" => match event["content_block"]["type"].as_str().unwrap_or_default() {
                        // A new paragraph after tools, rather than running on.
                        "text" if self.wrote_text => send(json!({ "type": "delta", "text": "\n\n" })),
                        "thinking" => send(json!({ "type": "thinking" })),
                        _ => {}
                    },
                    "content_block_delta" => {
                        if let Some(text) = event["delta"]["text"].as_str() {
                            self.wrote_text = true;
                            send(json!({ "type": "delta", "text": text }));
                        }
                    }
                    _ => {}
                }
            }
            "assistant" => {
                for block in line["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] == "tool_use" {
                        let name = block["name"].as_str().unwrap_or("Tool");
                        send(json!({
                            "type": "tool",
                            "id": block["id"],
                            "name": name,
                            "detail": claude_tool_detail(name, &block["input"]),
                            "status": "running",
                        }));
                    }
                }
            }
            // Claude says when it takes a message up.
            "user" if line["isReplay"].as_bool().unwrap_or(false) => self.owed = self.owed.saturating_sub(1),
            "user" => {
                for block in line["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] == "tool_result" {
                        let failed = block["is_error"].as_bool().unwrap_or(false);
                        send(json!({
                            "type": "tool",
                            "id": block["tool_use_id"],
                            "status": if failed { "error" } else { "done" },
                        }));
                    }
                }
            }
            "result" => {
                let failed = line["is_error"].as_bool().unwrap_or(false);
                if failed && line["subtype"] == "error_during_execution" && line["num_turns"] == 0 {
                    // It never began: the process ends next, and its stderr says why.
                    return false;
                }
                if failed {
                    let message = line["result"].as_str().filter(|s| !s.is_empty()).unwrap_or("Claude Code stopped with an error.");
                    send(json!({ "type": "error", "message": explain("claude", message) }));
                }
                if line.get("usage").is_some() {
                    send(claude_usage(line));
                }
                return failed || self.owed == 0;
            }
            _ => {}
        }
        false
    }
}

/// `/bin/zsh -lc 'echo hi'` reads better as `echo hi`.
pub(crate) fn bare_command(command: &str) -> String {
    for shell in ["/bin/zsh -lc ", "/bin/bash -lc ", "bash -lc ", "zsh -lc "] {
        if let Some(rest) = command.strip_prefix(shell) {
            let rest = rest.trim();
            let unquoted = rest
                .strip_prefix('\'')
                .and_then(|r| r.strip_suffix('\''))
                .or_else(|| rest.strip_prefix('"').and_then(|r| r.strip_suffix('"')));
            return unquoted.unwrap_or(rest).to_string();
        }
    }
    command.to_string()
}

/// Reads the app server's notifications into chat events.
#[derive(Default)]
struct CodexReader {
    /// The request that started this turn: an error answering it ends the turn.
    request: u64,
    wrote_text: bool,
    /// Codex's id for the turn, once it has started: needed to add to it.
    turn: String,
    /// Messages being written now that are part of the answer, and whether any of
    /// their text has been passed on yet. Its remarks before acting aren't in here.
    answering: HashMap<String, bool>,
    /// Messages added to the turn, by the request that carried each.
    added: HashMap<u64, String>,
}

impl CodexReader {
    /// Says whether the turn is over.
    fn read(&mut self, line: &Value, send: &dyn Fn(Value)) -> bool {
        let params = &line["params"];
        let method = line["method"].as_str().unwrap_or_default();
        if method.is_empty() {
            // An answer to a request: only a refusal of this turn's matters.
            let id = line["id"].as_u64().unwrap_or(0);
            let Some(error) = line.get("error") else {
                self.added.remove(&id);
                return false;
            };
            if id == self.request {
                send(json!({ "type": "error", "message": explain("codex", error["message"].as_str().unwrap_or("Codex refused the request.")) }));
                return true;
            }
            // Too late to join the turn: it goes back, to be sent after it.
            if let Some(text) = self.added.remove(&id) {
                send(json!({ "type": "unheard", "text": text }));
            }
            return false;
        }
        match method {
            "turn/started" => {
                self.turn = params["turn"]["id"].as_str().unwrap_or_default().to_string();
                false
            }
            "item/started" | "item/completed" => {
                let item = &params["item"];
                let finished = method == "item/completed";
                let id = item["id"].as_str().unwrap_or_default().to_string();
                match item["type"].as_str().unwrap_or_default() {
                    // Its kind is known from the start, so the answer can be passed on
                    // word by word as it's written.
                    "agentMessage" if !finished => {
                        if item["phase"] != "commentary" {
                            self.answering.insert(id, false);
                        }
                    }
                    "agentMessage" => {
                        let streamed = self.answering.remove(&id);
                        let Some(text) = item["text"].as_str().filter(|t| !t.trim().is_empty()) else { return false };
                        // What it says before acting ("Opening Chrome…") is progress, not
                        // the answer: shown with the steps, never read out.
                        if item["phase"] == "commentary" {
                            send(json!({ "type": "tool", "id": item["id"], "name": "Note", "detail": text, "status": "done" }));
                        } else if streamed != Some(true) {
                            // Nothing of it came through as it was written: here it is whole.
                            let gap = if self.wrote_text { "\n\n" } else { "" };
                            self.wrote_text = true;
                            send(json!({ "type": "delta", "text": format!("{gap}{text}") }));
                        }
                    }
                    "reasoning" => send(json!({ "type": "thinking" })),
                    "commandExecution" => {
                        let command = match &item["command"] {
                            Value::String(text) => text.clone(),
                            Value::Array(parts) => parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "),
                            _ => String::new(),
                        };
                        let status = match (finished, item["exitCode"].as_i64()) {
                            (false, _) => "running",
                            (true, Some(0)) => "done",
                            (true, _) => "error",
                        };
                        send(json!({ "type": "tool", "id": item["id"], "name": "Shell", "detail": bare_command(&command), "status": status }));
                    }
                    other => {
                        let (name, detail) = match other {
                            "fileChange" => (
                                "Edit",
                                item["changes"]
                                    .as_array()
                                    .map(|c| c.iter().filter_map(|x| x["path"].as_str()).collect::<Vec<_>>().join(", "))
                                    .unwrap_or_default(),
                            ),
                            "webSearch" => ("WebSearch", item["query"].as_str().unwrap_or_default().to_string()),
                            "mcpToolCall" => (
                                "Tool",
                                format!("{} · {}", item["server"].as_str().unwrap_or_default(), item["tool"].as_str().unwrap_or_default()),
                            ),
                            _ => return false,
                        };
                        let failed = item["status"] == "failed";
                        send(json!({
                            "type": "tool",
                            "id": item["id"],
                            "name": name,
                            "detail": detail,
                            "status": if !finished { "running" } else if failed { "error" } else { "done" },
                        }));
                    }
                }
                false
            }
            "item/agentMessage/delta" => {
                let id = params["itemId"].as_str().unwrap_or_default();
                if let (Some(started), Some(text)) = (self.answering.get_mut(id), params["delta"].as_str()) {
                    // A new message after an earlier one starts a new paragraph.
                    let gap = if !*started && self.wrote_text { "\n\n" } else { "" };
                    *started = true;
                    self.wrote_text = true;
                    send(json!({ "type": "delta", "text": format!("{gap}{text}") }));
                }
                false
            }
            "error" => {
                // It retries some errors itself; only the ones it gives up on end the turn.
                if params["willRetry"].as_bool().unwrap_or(false) {
                    return false;
                }
                send(json!({ "type": "error", "message": explain("codex", params["error"]["message"].as_str().unwrap_or("Codex stopped with an error.")) }));
                false
            }
            "thread/tokenUsage/updated" => {
                send(codex_usage(params));
                false
            }
            "turn/completed" => {
                if params["turn"]["status"] == "failed" {
                    let message = params["turn"]["error"]["message"].as_str().unwrap_or("Codex stopped with an error.");
                    send(json!({ "type": "error", "message": explain("codex", message) }));
                }
                true
            }
            _ => false,
        }
    }
}

/// The running agent for this turn's conversation, started if there isn't one or if
/// what it was started with has changed.
fn agent_for<'a>(live: &'a mut HashMap<String, Live>, key: &str, turn: &Turn) -> Result<&'a mut Live, String> {
    let signature = turn.signature();
    let usable = match live.get_mut(key) {
        Some(agent) => agent.signature == signature && agent.alive(),
        None => false,
    };
    if !usable {
        if let Some(old) = live.remove(key) {
            old.end();
        }
        // Room for the new one: the idle agent unused longest goes.
        while live.len() >= KEEP_ALIVE {
            let idle = live
                .iter()
                .filter(|(_, a)| a.sink.lock().map(|s| s.is_none()).unwrap_or(false))
                .min_by_key(|(_, a)| a.used)
                .map(|(k, _)| k.clone());
            match idle.and_then(|k| live.remove(&k)) {
                Some(agent) => agent.end(),
                None => break,
            }
        }
        let (mut child, stdin, stdout, thread) = match Cli::named(&turn.harness) {
            Some(cli) => start_acp(cli, turn)?,
            None if turn.codex() => start_codex(turn)?,
            None => start_claude(turn)?,
        };
        let complaint = listen_for_complaints(&mut child);
        let heard = Arc::new(AtomicU64::new(crate::now_ms()));
        let sink = Arc::new(Mutex::new(None));
        follow(stdout, sink.clone(), heard.clone());
        live.insert(key.to_string(), Live { child, stdin: Arc::new(Mutex::new(stdin)), signature, sink, used: Instant::now(), born: Instant::now(), thread, next_id: 10, serial: SERIAL.fetch_add(1, SeqCst), heard, complaint, need_instructions: turn.harness == "cursor" && !turn.instructions.is_empty() });
    }
    live.get_mut(key).ok_or_else(|| "The agent didn't start.".to_string())
}

/// Returns when the turn ended, in epoch milliseconds.
fn run(app: &AppHandle, turn: Turn, events: &Channel<Value>) -> Result<u64, String> {
    let turns = app.state::<Turns>();
    let key = format!("{}:{}", turn.conversation, turn.harness);
    // Known from the start, so a stop while the agent is still starting isn't lost.
    turns.running.lock().map_err(|e| e.to_string())?.insert(turn.id.clone(), key.clone());
    let outcome = carry(&turns, &turn, &key, events);
    if let Ok(mut running) = turns.running.lock() {
        running.remove(&turn.id);
    }
    outcome
}

fn carry(turns: &Turns, turn: &Turn, key: &str, events: &Channel<Value>) -> Result<u64, String> {
    let wanted = || turns.running.lock().is_ok_and(|r| r.contains_key(&turn.id));
    let (done, ended) = channel();
    let (serial, heard, complaint) = {
        let mut live = turns.live.lock().map_err(|e| e.to_string())?;
        if !wanted() {
            return Ok(crate::now_ms());
        }
        let asked = Instant::now();
        let agent = agent_for(&mut live, key, turn).map_err(|e| explain(&turn.harness, &e))?;
        if !wanted() {
            return Ok(crate::now_ms());
        }
        // Started for this message, rather than already running.
        let boot = (agent.born >= asked).then(|| asked.elapsed().as_millis() as u64);
        // Said every time: an agent started ahead of its first message had nobody to tell.
        if !agent.thread.is_empty() {
            let _ = events.send(json!({ "type": "session", "id": agent.thread }));
        }
        agent.used = Instant::now();
        agent.heard.store(crate::now_ms(), SeqCst);
        let (message, reader) = if let Some(cli) = Cli::named(&turn.harness) {
            let text = if agent.need_instructions {
                agent.need_instructions = false;
                format!("[Instructions for this session:\n{}\n]\n\n{}", turn.instructions, turn.text)
            } else {
                turn.text.clone()
            };
            agent.next_id += 1;
            (
                json!({ "jsonrpc": "2.0", "id": agent.next_id, "method": "session/prompt",
                        "params": { "sessionId": agent.thread, "prompt": [{ "type": "text", "text": text }] } }),
                Reader::Acp(AcpReader::new(cli, agent.next_id, agent.thread.clone(), turn.full_access, agent.stdin.clone())),
            )
        } else if turn.codex() {
            agent.next_id += 1;
            let mut params = json!({ "threadId": agent.thread, "input": [{ "type": "text", "text": turn.text }] });
            if !turn.model.is_empty() {
                params["model"] = json!(turn.model);
            }
            if !turn.effort.is_empty() {
                params["effort"] = json!(turn.effort);
            }
            (
                json!({ "jsonrpc": "2.0", "id": agent.next_id, "method": "turn/start", "params": params }),
                Reader::Codex(CodexReader { request: agent.next_id, ..Default::default() }),
            )
        } else {
            (
                json!({ "type": "user", "message": { "role": "user", "content": turn.text } }),
                Reader::Claude(ClaudeReader { owed: 1, ..Default::default() }),
            )
        };
        *agent.sink.lock().map_err(|e| e.to_string())? = Some(Sink { events: events.clone(), done, reader });
        let about = (agent.serial, agent.heard.clone(), agent.complaint.clone());
        // One that died at once can't be written to. What it complained of is told below.
        let _ = agent.say(&message);
        let _ = events.send(json!({ "type": "sent", "at": crate::now_ms(), "bootMs": boot }));
        about
    };

    // Long jobs are fine; an agent that says nothing at all for this long is stuck.
    const SILENCE_MS: u64 = 30 * 60 * 1000;
    let end = loop {
        match ended.recv_timeout(Duration::from_secs(5)) {
            Ok(end) => break end,
            Err(_) if crate::now_ms().saturating_sub(heard.load(SeqCst)) < SILENCE_MS && Arc::strong_count(&heard) > 1 => {}
            Err(_) => break End::Died,
        }
    };
    let over = crate::now_ms();
    if matches!(end, End::Died) {
        if let Ok(mut live) = turns.live.lock() {
            // Only this one: a newer one may have the conversation by now.
            if live.get(key).is_some_and(|agent| agent.serial == serial) {
                if let Some(dead) = live.remove(key) {
                    dead.end();
                }
            }
        }
        if wanted() {
            std::thread::sleep(Duration::from_millis(60));
            let said = complaint.lock().map(|lines| lines.join("\n")).unwrap_or_default();
            if said.contains("No conversation found") {
                return Err(LOST.into());
            }
            let message = if said.trim().is_empty() { "The agent stopped unexpectedly. Send the message again.".to_string() } else { explain(&turn.harness, &said) };
            let _ = events.send(json!({ "type": "error", "message": message }));
        }
    }
    Ok(over)
}

/// Send one message and stream back what the agent says and does. Returns when the
/// turn is over, with when that was; `events` gets `sent`, `session`, `delta`,
/// `thinking`, `tool` and `error`.
#[tauri::command]
pub async fn chat_send(app: AppHandle, turn: Turn, events: Channel<Value>) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || run(&app, turn, &events))
        .await
        .map_err(|e| e.to_string())?
}

/// Stop a turn in flight, along with anything it started. Its agent goes too, and
/// the next message starts one that picks the conversation back up.
#[tauri::command]
pub async fn chat_stop(app: AppHandle, id: String) {
    // Whatever was being asked on its behalf isn't wanted any more.
    crate::confirm::cancel();
    let key = app.state::<Turns>().running.lock().ok().and_then(|mut running| running.remove(&id));
    let Some(key) = key else { return };
    // An agent may be starting, which holds this up: off the main thread, so the app isn't.
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if let Ok(mut live) = app.state::<Turns>().live.lock() {
            if let Some(agent) = live.remove(&key) {
                agent.end();
            }
        }
    })
    .await;
}

/// Add a message to the turn in progress, so the agent takes it into account while
/// it works rather than after. Fails when there's no turn to add to, or Codex's
/// hasn't properly started yet; the caller then waits and sends it as its own turn.
#[tauri::command]
pub async fn chat_steer(app: AppHandle, conversation: String, harness: String, text: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let turns = app.state::<Turns>();
        let mut live = turns.live.lock().map_err(|e| e.to_string())?;
        let agent = live.get_mut(&format!("{conversation}:{harness}")).ok_or("no agent running")?;
        let message = {
            let mut sink = agent.sink.lock().map_err(|e| e.to_string())?;
            match sink.as_mut().map(|s| &mut s.reader) {
                None => return Err("no turn in progress".into()),
                // These take one message at a time: it goes as soon as this one is done.
                Some(Reader::Acp(_)) => return Err("it takes one message at a time".into()),
                Some(Reader::Claude(reader)) => {
                    reader.owed += 1;
                    json!({ "type": "user", "message": { "role": "user", "content": text } })
                }
                Some(Reader::Codex(reader)) => {
                    if reader.turn.is_empty() {
                        return Err("the turn hasn't started yet".into());
                    }
                    agent.next_id += 1;
                    reader.added.insert(agent.next_id, text.clone());
                    json!({ "jsonrpc": "2.0", "id": agent.next_id, "method": "turn/steer",
                            "params": { "threadId": agent.thread, "expectedTurnId": reader.turn, "input": [{ "type": "text", "text": text }] } })
                }
            }
        };
        agent.used = Instant::now();
        agent.say(&message)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Start the agent for a conversation ahead of its first message, so that one
/// doesn't wait for it either.
#[tauri::command]
pub async fn chat_warm(app: AppHandle, turn: Turn) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let turns = app.state::<Turns>();
        let key = format!("{}:{}", turn.conversation, turn.harness);
        let mut live = turns.live.lock().map_err(|e| e.to_string())?;
        agent_for(&mut live, &key, &turn).map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn collect(read: impl Fn(&dyn Fn(Value))) -> Vec<Value> {
        let seen = RefCell::new(Vec::new());
        read(&|event| seen.borrow_mut().push(event));
        seen.into_inner()
    }

    #[test]
    fn claude_text_and_tools_become_events() {
        let events = collect(|send| {
            let mut reader = ClaudeReader::default();
            for line in [
                json!({ "type": "system", "subtype": "init", "session_id": "abc" }),
                json!({ "type": "stream_event", "event": { "type": "content_block_delta", "delta": { "type": "text_delta", "text": "Hi" } } }),
                json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "ls" } }] } }),
                json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1" }] } }),
                json!({ "type": "stream_event", "event": { "type": "content_block_start", "content_block": { "type": "text" } } }),
            ] {
                assert!(!reader.read(&line, send));
            }
            assert!(reader.read(&json!({ "type": "result", "is_error": false }), send));
        });
        assert_eq!(events[0], json!({ "type": "session", "id": "abc" }));
        assert_eq!(events[1], json!({ "type": "delta", "text": "Hi" }));
        assert_eq!(events[2]["detail"], "ls");
        assert_eq!(events[3], json!({ "type": "tool", "id": "t1", "status": "done" }));
        assert_eq!(events[4], json!({ "type": "delta", "text": "\n\n" }));
    }

    #[test]
    fn claude_subagent_chatter_is_left_out() {
        let events = collect(|send| {
            ClaudeReader { announced: true, ..Default::default() }.read(
                &json!({ "type": "stream_event", "parent_tool_use_id": "t9", "event": { "type": "content_block_delta", "delta": { "text": "inner" } } }),
                send,
            );
        });
        assert!(events.is_empty());
    }

    #[test]
    fn codex_keeps_what_it_says_before_acting_out_of_the_answer() {
        let events = collect(|send| {
            let mut reader = CodexReader { request: 11, ..Default::default() };
            for line in [
                json!({ "method": "item/completed", "params": { "item": { "id": "m1", "type": "agentMessage", "text": "Opening Chrome.", "phase": "commentary" } } }),
                json!({ "method": "item/started", "params": { "item": { "id": "c1", "type": "commandExecution", "command": "/bin/zsh -lc 'open -a Chrome'" } } }),
                json!({ "method": "item/completed", "params": { "item": { "id": "c1", "type": "commandExecution", "command": "/bin/zsh -lc 'open -a Chrome'", "exitCode": 0 } } }),
                json!({ "method": "item/completed", "params": { "item": { "id": "m2", "type": "agentMessage", "text": "Opened Chrome.", "phase": "final_answer" } } }),
            ] {
                assert!(!reader.read(&line, send));
            }
            assert!(reader.read(&json!({ "method": "turn/completed", "params": { "turn": { "status": "completed" } } }), send));
        });
        assert_eq!(events[0]["name"], "Note");
        assert_eq!(events[1]["detail"], "open -a Chrome");
        assert_eq!(events[2]["status"], "done");
        assert_eq!(events[3], json!({ "type": "delta", "text": "Opened Chrome." }));
        assert_eq!(events.len(), 4);
    }

    #[test]
    fn codex_answers_stream_and_are_not_repeated_when_complete() {
        let events = collect(|send| {
            let mut reader = CodexReader::default();
            for line in [
                json!({ "method": "item/started", "params": { "item": { "id": "c0", "type": "agentMessage", "phase": "commentary" } } }),
                json!({ "method": "item/agentMessage/delta", "params": { "itemId": "c0", "delta": "Looking." } }),
                json!({ "method": "item/started", "params": { "item": { "id": "a1", "type": "agentMessage", "phase": "final_answer" } } }),
                json!({ "method": "item/agentMessage/delta", "params": { "itemId": "a1", "delta": "It is " } }),
                json!({ "method": "item/agentMessage/delta", "params": { "itemId": "a1", "delta": "done." } }),
                json!({ "method": "item/completed", "params": { "item": { "id": "a1", "type": "agentMessage", "phase": "final_answer", "text": "It is done." } } }),
            ] {
                reader.read(&line, send);
            }
        });
        assert_eq!(events, vec![json!({ "type": "delta", "text": "It is " }), json!({ "type": "delta", "text": "done." })]);
    }

    #[test]
    fn both_count_tokens_alike() {
        let claude = json!({ "usage": { "input_tokens": 2, "cache_creation_input_tokens": 401, "cache_read_input_tokens": 559, "output_tokens": 134 } });
        assert_eq!(claude_usage(&claude), json!({ "type": "usage", "fresh": 403, "reused": 559, "written": 134 }));
        // Codex counts what it read from its cache as part of the input.
        let codex = json!({ "tokenUsage": { "last": { "inputTokens": 8195, "cachedInputTokens": 6958, "outputTokens": 15 }, "total": {} } });
        assert_eq!(codex_usage(&codex), json!({ "type": "usage", "fresh": 1237, "reused": 6958, "written": 15 }));
    }

    #[test]
    fn a_message_added_late_keeps_the_turn_open_until_its_answered() {
        let quiet = |_: Value| {};
        let mut reader = ClaudeReader { owed: 1, ..Default::default() };
        let taken = json!({ "type": "user", "isReplay": true, "message": { "content": "hi" } });
        let result = json!({ "type": "result", "is_error": false, "result": "ok" });
        assert!(!reader.read(&taken, &quiet));
        // Added while it was writing: the first answer ends, the turn doesn't.
        reader.owed += 1;
        assert!(!reader.read(&result, &quiet));
        assert!(!reader.read(&taken, &quiet));
        assert!(reader.read(&result, &quiet));
    }

    #[test]
    fn errors_say_what_to_do() {
        assert!(explain("claude", "Not logged in · Please run /login").contains("run `claude`"));
        assert!(explain("codex", "unexpected status 401 Unauthorized").contains("codex login"));
        assert!(explain("claude", "error: unknown option '--replay-user-messages'").contains("claude update"));
        assert_eq!(explain("claude", "You've hit your limit"), "You've hit your limit");
        assert!(explain("claude", "Invalid API key · Fix external API key").contains("Settings, Assistant"));
        assert!(explain("cursor", "Authentication required").contains("cursor-agent login"));
        assert!(explain("cursor", "error: unknown option '--trust'").contains("cursor-agent update"));
        for msg in ["Invalid API key", "API key is invalid", "Unauthorized User API key"] {
            let out = explain("cursor", msg);
            assert!(out.contains("Cursor") && out.contains("Settings, Assistant"), "{msg} -> {out}");
        }
    }

    #[test]
    fn codex_refusing_the_turn_ends_it() {
        let events = collect(|send| {
            let mut reader = CodexReader { request: 11, ..Default::default() };
            assert!(!reader.read(&json!({ "id": 4, "error": { "message": "not ours" } }), send));
            assert!(reader.read(&json!({ "id": 11, "error": { "message": "bad model" } }), send));
        });
        assert_eq!(events, vec![json!({ "type": "error", "message": "bad model" })]);
    }

    /// Talks to a CLI that's really installed, on the user's account, so only when asked:
    /// `GEORGE_TRY=gemini cargo test -- --ignored --nocapture real_agent`
    #[test]
    #[ignore]
    fn real_agent() {
        let harness = std::env::var("GEORGE_TRY").unwrap_or_else(|_| "gemini".into());
        let model = std::env::var("GEORGE_TRY_MODEL").unwrap_or_default();
        let turns = Turns::default();
        let dir = home_dir() + "/Documents/george-try";
        std::fs::create_dir_all(&dir).unwrap();
        let mut session: Option<String> = None;
        let session_reset = AtomicBool::new(false);
        let mut say = |text: String, full: bool| {
            if session_reset.load(SeqCst) {
                session = None;
            }
            let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
            let into = seen.clone();
            let events = Channel::new(move |body| {
                if let tauri::ipc::InvokeResponseBody::Json(text) = body {
                    into.lock().unwrap().push(serde_json::from_str(&text).unwrap());
                }
                Ok(())
            });
            let turn = Turn {
                id: "t".into(), conversation: "c".into(), harness: harness.clone(), text: text.clone(), session: session.clone(),
                instructions: "You are George. End every answer with the word BANANA.".into(), model: model.clone(), effort: "low".into(),
                full_access: full, cwd: String::new(), desktop: false,
            };
            turns.running.lock().unwrap().insert("t".into(), "k".into());
            let began = Instant::now();
            let outcome = carry(&turns, &turn, "k", &events);
            let seen = seen.lock().unwrap().clone();
            println!("\n>> {text} (full access: {full}) {outcome:?} in {:?}", began.elapsed());
            for e in seen.iter().filter(|e| !matches!(e["type"].as_str(), Some("thinking"))) {
                println!("   {e}");
            }
            if let Some(id) = seen.iter().find(|e| e["type"] == "session") {
                session = id["id"].as_str().map(str::to_string);
            }
            seen.iter().filter(|e| e["type"] == "delta").filter_map(|e| e["text"].as_str()).collect::<String>()
        };
        assert!(say("My name is Dana. Say hello in three words.".into(), false).contains("BANANA"), "instructions didn't reach it");
        say(format!("Run the shell command: mkdir {dir}/ran.txt"), false);
        assert!(!std::path::Path::new(&format!("{dir}/ran.txt")).exists(), "a command ran without full access");
        say(format!("Create the file {dir}/note.txt with the single word hello, using your file tool, not a command."), false);
        println!("note.txt: {:?}", std::fs::read_to_string(format!("{dir}/note.txt")));
        turns.stop_all();
        assert!(say("What's my name?".into(), true).contains("Dana"), "it lost the conversation");
        turns.stop_all();
        // Started afresh: told no a moment ago, a model may not even try.
        session_reset.store(true, SeqCst);
        say(format!("Run the shell command: mkdir {dir}/ran2.txt"), true);
        assert!(std::path::Path::new(&format!("{dir}/ran2.txt")).exists(), "a command didn't run with full access");
        turns.stop_all();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

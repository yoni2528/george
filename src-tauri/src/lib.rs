mod acp;
mod act;
mod bar;
mod buddy;
mod blue;
#[cfg(target_os = "macos")]
mod capture_mac;
mod chat;
mod confirm;
mod controller;
mod detect;
mod ear;
mod guard;
mod ink;
mod install;
mod keys;
mod page;
mod live;
mod local;
mod memory;
mod names;
mod navigation;
mod phone;
mod web;
mod pointer;
mod recorder;
mod release;
#[cfg(windows)]
mod sherpa;
mod speed;
mod stt;
mod sys;
mod tts;
mod update;
mod whisper;
#[cfg(windows)]
mod win;

use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Bring the window up from wherever it is.
#[tauri::command]
fn show_window(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// A line in George's log, for things that are hard to see from outside.
pub(crate) fn note(line: &str) {
    use std::io::Write;
    let path = detect::data_dir().join("george.log");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 2 * 1024 * 1024) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// Milliseconds since 1970, the same clock the windows use.
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// How big the timings may grow before the older half makes way.
const TIMINGS_LIMIT: u64 = 8 * 1024 * 1024;

/// Keep how long a request took, one line of JSON each. Stays on this Mac.
#[tauri::command]
async fn timing_write(line: serde_json::Value) -> Result<(), String> {
    use std::io::Write;
    let dir = detect::data_dir();
    let path = dir.join("timings.jsonl");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > TIMINGS_LIMIT) {
        let _ = std::fs::rename(&path, dir.join("timings.old.jsonl"));
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| e.to_string())?;
    // In one write, so two at once can't tangle.
    file.write_all(format!("{line}\n").as_bytes()).map_err(|e| e.to_string())
}

/// The same log, for the windows.
#[tauri::command]
fn log_line(line: String) {
    note(&line);
}

fn chats_file() -> std::path::PathBuf {
    detect::data_dir().join("chats.json")
}

/// The chats as they were saved; empty when there are none yet.
#[tauri::command]
async fn chats_read() -> Result<String, String> {
    match std::fs::read_to_string(chats_file()) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// Save the chats: written beside the old file and swapped in whole, so a crash or a
/// full disk leaves what was there. Only the user can read it.
#[tauri::command]
async fn chats_write(text: String) -> Result<(), String> {
    use std::io::Write;
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().map_err(|e| e.to_string())?;
    let fresh = chats_file().with_extension("new");
    std::fs::create_dir_all(detect::data_dir()).map_err(|e| e.to_string())?;
    let mut file = sys::private(std::fs::OpenOptions::new().create(true).write(true).truncate(true)).open(&fresh).map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes()).and_then(|()| file.sync_all()).map_err(|e| e.to_string())?;
    std::fs::rename(&fresh, chats_file()).map_err(|e| e.to_string())
}

/// Open a link from an answer in the browser. Web and mail addresses only: a file or
/// an app's own address could start something.
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    let lower = url.to_lowercase();
    if !["https://", "http://", "mailto:"].iter().any(|s| lower.starts_with(s)) {
        return Err("not a web address".into());
    }
    if sys::open(&url) { Ok(()) } else { Err("couldn't open it".into()) }
}

/// The talk shortcut in use, so it can be swapped.
#[derive(Default)]
struct TalkKey(Mutex<Option<Shortcut>>);

/// Set the global hold-to-talk shortcut, e.g. "alt+shift+Space". Empty turns it off.
#[tauri::command]
fn set_talk_shortcut(app: AppHandle, keys: String) -> Result<(), String> {
    let shortcuts = app.global_shortcut();
    let state = app.state::<TalkKey>();
    let mut current = state.0.lock().map_err(|e| e.to_string())?;
    if let Some(old) = current.take() {
        let _ = shortcuts.unregister(old);
    }
    if keys.trim().is_empty() {
        return Ok(());
    }
    let shortcut: Shortcut = keys.parse().map_err(|_| format!("Not a valid shortcut: {keys}"))?;
    shortcuts.register(shortcut).map_err(|e| {
        note(&format!("shortcut {keys} not registered: {e}"));
        format!("Couldn't take {keys}. Another app may be using it.")
    })?;
    note(&format!("shortcut {keys} registered"));
    *current = Some(shortcut);
    Ok(())
}

pub fn act_main(args: Vec<String>) -> i32 {
    local::learn_layout();
    act::main(args)
}

/// George as a small program of its own, to play a sound or read something aloud: see
/// `tts.rs`. Returns the exit code.
#[cfg(windows)]
pub fn sound_main(what: &str, args: &[String]) -> i32 {
    let said = |i: usize| args.get(i).map(String::as_str).unwrap_or_default();
    let done = if what == "play" { win::play(std::path::Path::new(said(0))) } else { win::say(said(2), said(0), said(1).parse().unwrap_or(0)) };
    done.map_or_else(|e| { note(&format!("{what}: {e}")); 1 }, |()| 0)
}

/// The tray menu's words, in English and in Hebrew.
#[cfg_attr(not(windows), allow(dead_code))]
const TRAY_OPEN: [&str; 2] = ["Open George", "פתיחת ג׳ורג׳"];
#[cfg_attr(not(windows), allow(dead_code))]
const TRAY_QUIT: [&str; 2] = ["Quit George", "יציאה מג׳ורג׳"];

/// The tray menu's items, kept so their words can follow the language George is shown in.
#[cfg(windows)]
struct TrayItems {
    open: tauri::menu::MenuItem<tauri::Wry>,
    quit: tauri::menu::MenuItem<tauri::Wry>,
}

/// Say the tray menu in Hebrew or in English. Only Windows has a tray menu.
#[tauri::command]
fn set_tray_language(app: AppHandle, hebrew: bool) -> Result<(), String> {
    let at = usize::from(hebrew);
    #[cfg(windows)]
    if let Some(items) = app.try_state::<TrayItems>() {
        items.open.set_text(TRAY_OPEN[at]).map_err(|e| e.to_string())?;
        items.quit.set_text(TRAY_QUIT[at]).map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    let _ = (app, at);
    Ok(())
}

/// Windows has no Dock to find George in once its window is put away.
#[cfg(windows)]
fn put_in_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    let (open, quit) = (MenuItem::with_id(app, "open", TRAY_OPEN[0], true, None::<&str>)?, MenuItem::with_id(app, "quit", TRAY_QUIT[0], true, None::<&str>)?);
    app.manage(TrayItems { open: open.clone(), quit: quit.clone() });
    let mut tray = tauri::tray::TrayIconBuilder::new()
        .tooltip("George")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| if event.id() == "quit" { app.exit(0) } else { show_window(app.clone()) })
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click { button: tauri::tray::MouseButton::Left, button_state: tauri::tray::MouseButtonState::Up, .. } = event {
                show_window(tray.app_handle().clone());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app).map(|_| ())
}

pub fn run() {
    tauri::Builder::default()
        // Left to itself, the window library takes the keyboard's raw input on Windows, and
        // the hooks George watches with hear nothing while his own window is in front.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        // Opened again while it's running: the one that's there comes up. Two would fight
        // over the talk key, the microphone and the questions in the bar.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_window(app.clone())))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    // Return, while a question is up.
                    if confirm::is_enter(shortcut) {
                        if event.state() == ShortcutState::Pressed {
                            confirm::entered();
                        }
                        return;
                    }
                    // Down starts listening, up sends: the window decides what a tap means.
                    let down = event.state() == ShortcutState::Pressed;
                    recorder::talk_key(down);
                    note(&format!("talk key {}", if down { "down" } else { "up" }));
                    let _ = app.emit("talk:key", down);
                })
                .build(),
        )
        .manage(chat::Turns::default())
        .manage(stt::Recorder::default())
        .manage(tts::Speaker::default())
        .manage(whisper::Whisper::default())
        .manage(TalkKey::default())
        .manage(recorder::TaskRecorder::default())
        .manage(bar::BarPlace::default())
        .invoke_handler(tauri::generate_handler![
            show_window,
            set_tray_language,
            tts::chime,
            local::front_context,
            buddy::buddy_enabled,
            ink::ink_shapes,
            page::page_get,
            page::page_save,
            page::page_close,
            web::web_state,
            web::web_serve,
            web::web_invite,
            ink::ink_button,
            ink::ink_erase,
            ink::cut_read,
            ink::cut_copy,
            ink::cut_reveal,
            local::local_run,
            local::front_app_name,
            log_line,
            timing_write,
            chats_read,
            chats_write,
            memory::memory_read,
            memory::memory_write,
            open_link,
            guard::guard_arm,
            phone::phones,
            phone::phone_invite,
            phone::phone_uninvite,
            phone::phone_unpair,
            phone::phone_tell,
            phone::phone_answer,
            phone::phone_asking,
            phone::phone_begin,
            phone::phone_end,
            confirm::confirm_answer,
            confirm::confirm_shown,
            confirm::confirm_hold,
            confirm::confirm_release,
            confirm::confirm_writing,
            live::live_run,
            live::live_add,
            live::live_stop,
            live::live_warm,
            live::live_glance,
            live::live_ahead,
            live::live_ahead_cancel,
            live::live_rest,
            recorder::recording_start,
            recorder::recording_stop,
            recorder::recording_discard,
            recorder::recording_say,
            recorder::routines_list,
            bar::bar_frame,
            controller::controller_map,
            pointer::controller_pointer_permission,
            pointer::desktop::controller_desktop_mouse,
            pointer::desktop::controller_type_text,
            tts::blue_voices,
            blue::blue_status,
            blue::blue_install,
            blue::blue_cancel,
            blue::blue_remove,
            blue::blue_warm,
            update::update_ready,
            release::update_check,
            release::version,
            update::update_restart,
            set_talk_shortcut,
            detect::detect_machine,
            detect::agent_models,
            chat::chat_send,
            chat::chat_stop,
            chat::chat_warm,
            chat::chat_steer,
            ear::ear_start,
            ear::ear_stop,
            ear::ear_awake,
            ear::ear_short_command,
            ear::ear_text,
            names::named_there,
            names::named_press,
            names::names_ready,
            stt::record_start,
            stt::record_stop,
            stt::record_snapshot,
            stt::record_spectrum,
            stt::voice_level,
            stt::record_cancel,
            stt::record_input_devices,
            stt::transcribe,
            tts::tts_speak,
            tts::tts_stop,
            whisper::whisper_download,
            whisper::whisper_cancel_download,
            whisper::whisper_delete_model,
            install::install_tool,
            keys::key_status,
            keys::key_set,
            keys::key_check,
            install::permissions,
            install::permission_ask,
            whisper::whisper_start,
            whisper::whisper_stop,
        ])
        .setup(|app| {
            release::tidy();
            local::learn_layout();
            #[cfg(windows)]
            put_in_tray(app)?;
            controller::watch(app.handle().clone());
            bar::create(app.handle());
            buddy::create(app.handle());
            std::thread::spawn(act::install_script);
            // What's in the Start menu, asked for now so the first "open" doesn't wait for it.
            #[cfg(windows)]
            std::thread::spawn(win::installed_apps);
            confirm::serve(app.handle().clone());
            phone::serve(app.handle().clone());
            web::serve(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building the app")
        .run(|app, event| {
            match &event {
                // The red button puts the window away. George goes on: everything it does is
                // run from that window, and the talk key and the bar need it.
                RunEvent::WindowEvent { label, event: tauri::WindowEvent::CloseRequested { api, .. }, .. } if label == "main" => {
                    api.prevent_close();
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                }
                // Clicked in the Dock, or opened again.
                #[cfg(target_os = "macos")]
                RunEvent::Reopen { .. } => show_window(app.clone()),
                _ => {}
            }
            // Nothing George started should outlive it.
            if let RunEvent::Exit = event {
                app.state::<chat::Turns>().stop_all();
                app.state::<tts::Speaker>().hush();
                app.state::<whisper::Whisper>().shutdown();
                live::close();
                blue::rest();
                #[cfg(target_os = "macos")]
                local::names_no_more();
            }
        });
}

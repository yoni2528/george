//! Separate from chats, so deleting a saved item never rewrites chat history.
use crate::{detect, sys};
use std::{fs, io::Write, path::Path, sync::Mutex};
use tauri::WebviewWindow;

fn main_only(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Memory is only available in George's main window.".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn memory_read(window: WebviewWindow) -> Result<String, String> {
    main_only(&window)?;
    match fs::read_to_string(detect::data_dir().join("memory.json")) {
        Ok(text) if !text.is_empty() => Ok(text),
        Ok(_) => Err("Empty memory file".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.to_string()),
    }
}

fn save(path: &Path, text: &str) -> Result<(), String> {
    if text.len() > 256 * 1024 {
        return Err("Memory is too large".into());
    }
    let data: serde_json::Value = serde_json::from_str(text).map_err(|_| "Invalid memory")?;
    if data["version"] != 1
        || !data["enabled"].is_boolean()
        || data["entries"].as_array().is_none_or(|e| e.len() > 100)
    {
        return Err("Invalid memory".into());
    }
    let fresh = path.with_extension(format!(
        "{}.new",
        getrandom::u64().map_err(|e| e.to_string())?
    ));
    let mut file = sys::private(fs::OpenOptions::new().create_new(true).write(true))
        .open(&fresh)
        .map_err(|e| e.to_string())?;
    let result = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    result.and_then(|()| fs::rename(&fresh, path)).map_err(|e| {
        let _ = fs::remove_file(fresh);
        e.to_string()
    })
}

#[tauri::command]
pub async fn memory_write(window: WebviewWindow, text: String) -> Result<(), String> {
    main_only(&window)?;
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().map_err(|e| e.to_string())?;
    let root = detect::data_dir();
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    save(&root.join("memory.json"), &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_snapshot_survives_invalid_replacement_and_clears() {
        let path =
            std::env::temp_dir().join(format!("george-memory-{}.json", getrandom::u64().unwrap()));
        let valid = r#"{"version":1,"enabled":true,"entries":[{"cue":"work","value":"Chrome"}]}"#;
        save(&path, valid).unwrap();
        assert!(save(&path, "bad").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), valid);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let clear = r#"{"version":1,"enabled":false,"entries":[]}"#;
        save(&path, clear).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), clear);
        fs::remove_file(path).unwrap();
    }
}

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Tauri copies the `dddparser` sidecar next to the app executable (bundle and dev builds).
fn parser_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no exe dir")?;
    Ok(dir.join(format!("dddparser{}", std::env::consts::EXE_SUFFIX)))
}

fn run_parser(parser: &Path, bytes: &[u8], vu: bool) -> Result<serde_json::Value, String> {
    let mut cmd = Command::new(parser);
    cmd.arg(if vu { "-vu" } else { "-card" }).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("cannot start parser: {e}"))?;
    child
        .stdin
        .take()
        .ok_or("no stdin")?
        .write_all(bytes)
        .map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    serde_json::from_slice(&out.stdout).map_err(|e| format!("parser output: {e}"))
}

#[tauri::command]
async fn load_folder(path: String) -> Result<tacho_core::FolderData, String> {
    let parser = parser_path()?;
    tauri::async_runtime::spawn_blocking(move || {
        tacho_core::load_folder(Path::new(&path), |b, vu| run_parser(&parser, b, vu))
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![load_folder])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

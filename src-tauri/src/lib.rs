use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::Manager;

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

/// Parser output cached by file content, so a reload only parses new files.
fn parse_cached(cache: &Path, parser: &Path, bytes: &[u8], vu: bool) -> Result<serde_json::Value, String> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (bytes, vu).hash(&mut h);
    let file = cache.join(format!("{:016x}-{}.json", h.finish(), bytes.len()));
    if let Some(v) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        return Ok(v);
    }
    let v = run_parser(parser, bytes, vu)?;
    // a failed cache write only costs a re-parse next time
    let _ = std::fs::create_dir_all(cache).and_then(|_| std::fs::write(&file, v.to_string()));
    Ok(v)
}

#[tauri::command]
async fn load_folder(app: tauri::AppHandle, path: String) -> Result<tacho_core::FolderData, String> {
    let parser = parser_path()?;
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("parsed");
    tauri::async_runtime::spawn_blocking(move || {
        tacho_core::load_folder(Path::new(&path), |b, vu| parse_cached(&cache, &parser, b, vu))
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(serde::Deserialize)]
struct Sheet {
    name: String,
    /// first row is the header
    rows: Vec<Vec<serde_json::Value>>,
}

#[tauri::command]
fn export_xlsx(path: String, sheets: Vec<Sheet>) -> Result<(), String> {
    use rust_xlsxwriter::{Format, Workbook};
    let mut wb = Workbook::new();
    let bold = Format::new().set_bold();
    for sh in sheets {
        let ws = wb.add_worksheet();
        ws.set_name(&sh.name).map_err(|e| e.to_string())?;
        for (r, row) in sh.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let (r, c) = (r as u32, c as u16);
                let res = match cell {
                    serde_json::Value::Number(n) => ws.write_number(r, c, n.as_f64().unwrap_or(0.0)).map(|_| ()),
                    serde_json::Value::String(t) if r == 0 => ws.write_string_with_format(r, c, t, &bold).map(|_| ()),
                    serde_json::Value::String(t) => ws.write_string(r, c, t).map(|_| ()),
                    _ => Ok(()),
                };
                res.map_err(|e| e.to_string())?;
            }
        }
        ws.autofit();
    }
    wb.save(&path).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![load_folder, export_xlsx])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_xlsx_with_text_and_numbers() {
        let path = std::env::temp_dir().join("tacho-export-test.xlsx");
        let rows = serde_json::from_str(r#"[["Datum","Km"],["2026-12-07",46],["2026-12-08",""]]"#).unwrap();
        export_xlsx(path.to_string_lossy().into(), vec![Sheet { name: "Dny".into(), rows }]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..2], b"PK", "xlsx is a zip file");
    }
}

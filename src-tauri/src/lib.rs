pub mod buffer;
pub mod config;
pub mod modbus;
pub mod pipeline;
pub mod protocol;
pub mod serial;
pub mod state;
pub mod supabase;

use config::Config;
use protocol::Reading;
use state::{AppState, StatusSnapshot};
use std::sync::Arc;
use supabase::Uploader;
use tauri::{Manager, State};

fn config_path(app: &tauri::AppHandle) -> std::path::PathBuf {
    app.path()
        .app_config_dir()
        .expect("app config dir")
        .join("config.json")
}

#[tauri::command]
fn list_serial_ports() -> Vec<serial::PortInfo> {
    serial::list_ports()
}

#[tauri::command]
fn get_config(app: tauri::AppHandle) -> Config {
    Config::load(&config_path(&app))
}

#[tauri::command]
fn set_config(app: tauri::AppHandle, config: Config) -> Result<(), String> {
    config.save(&config_path(&app)).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_status(state: State<Arc<AppState>>) -> StatusSnapshot {
    state.snapshot()
}

/// 在專屬 OS 執行緒上以 current-thread runtime 跑 pipeline。
/// 這樣 run_pipeline 的 future 不必是 Send（rusqlite::Connection 為 !Send），
/// Outbox/連線都留在這條執行緒上。
fn spawn_pipeline(handle: tauri::AppHandle, st: Arc<AppState>, cfg: Config) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build pipeline runtime");
        rt.block_on(pipeline::run_pipeline(handle, st, cfg));
    });
}

#[tauri::command]
fn start_pipeline(app: tauri::AppHandle, state: State<Arc<AppState>>) -> Result<(), String> {
    if *state.running.lock().unwrap() {
        return Err("已在執行中".into());
    }
    let cfg = Config::load(&config_path(&app));
    if !cfg.is_complete() {
        return Err("設定不完整".into());
    }
    *state.running.lock().unwrap() = true;
    spawn_pipeline(app.clone(), state.inner().clone(), cfg);
    Ok(())
}

#[tauri::command]
fn stop_pipeline(state: State<Arc<AppState>>) {
    *state.running.lock().unwrap() = false;
}

#[tauri::command]
async fn test_supabase(url: String, key: String) -> Result<(), String> {
    let up = supabase::SupabaseUploader::new(url, key);
    // 故意送空陣列驗證連線/金鑰；PostgREST 對空陣列回 2xx。
    up.upload_raw("readings", "[]").await.map_err(|e| e.to_string())
}

#[tauri::command]
fn decode_registers(registers: Vec<u16>) -> Result<Reading, String> {
    protocol::decode(&registers).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(Arc::new(AppState::default()))
        .setup(|app| {
            // 設定齊全則自動啟動 pipeline
            let cfg = Config::load(&config_path(&app.handle()));
            if cfg.is_complete() {
                let state: State<Arc<AppState>> = app.state();
                *state.running.lock().unwrap() = true;
                spawn_pipeline(app.handle().clone(), state.inner().clone(), cfg);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_serial_ports,
            get_config,
            set_config,
            get_status,
            start_pipeline,
            stop_pipeline,
            test_supabase,
            decode_registers
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

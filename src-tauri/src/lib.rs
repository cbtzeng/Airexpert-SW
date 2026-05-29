pub mod protocol;
pub mod config;
pub mod buffer;
pub mod supabase;
pub mod modbus;
pub mod pipeline;
pub mod serial;
pub mod state;

use protocol::Reading;

/// 開發/測試用：把一批暫存器值解碼為結構化讀數。
/// 之後串接真實 Modbus 後，這個指令可被輪詢任務的輸出取代或共用。
#[tauri::command]
fn decode_registers(registers: Vec<u16>) -> Result<Reading, String> {
    protocol::decode(&registers).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![decode_registers])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

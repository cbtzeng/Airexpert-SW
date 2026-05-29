//! App 設定：序列埠、輪詢間隔、Supabase 連線、機台識別。
//! 以 JSON 存於 Tauri 設定目錄。anon key 設計上可公開，明文存放。

use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub serial_port: String,
    pub modbus_address: u8,
    pub poll_interval_secs: u64,
    pub supabase_url: String,
    pub supabase_anon_key: String,
    pub machine_id: Uuid,
    pub machine_name: String,
    pub machine_model: String,
    pub outbox_cap: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            serial_port: String::new(),
            modbus_address: 1,
            poll_interval_secs: 5,
            supabase_url: String::new(),
            supabase_anon_key: String::new(),
            machine_id: Uuid::nil(),
            machine_name: String::new(),
            machine_model: String::new(),
            outbox_cap: 100_000,
        }
    }
}

impl Config {
    /// 設定是否齊全到可以自動連線並上傳。
    pub fn is_complete(&self) -> bool {
        !self.serial_port.is_empty()
            && !self.supabase_url.is_empty()
            && !self.supabase_anon_key.is_empty()
            && self.machine_id != Uuid::nil()
            && self.poll_interval_secs > 0
    }

    /// 從 JSON 檔載入；檔不存在或 JSON 損毀則回傳預設值（並補上新的 machine_id）。
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| {
                let mut c = Config::default();
                c.machine_id = Uuid::new_v4();
                c
            })
    }

    /// 存成 JSON（建立父目錄）。
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let s = serde_json::to_string_pretty(self).expect("config serializes");
        std::fs::write(path, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_incomplete() {
        assert!(!Config::default().is_complete());
    }

    #[test]
    fn complete_config_is_complete() {
        let c = Config {
            serial_port: "/dev/tty.usbserial-1".into(),
            supabase_url: "https://x.supabase.co".into(),
            supabase_anon_key: "key".into(),
            machine_id: Uuid::new_v4(),
            ..Default::default()
        };
        assert!(c.is_complete());
    }

    #[test]
    fn load_missing_file_generates_machine_id() {
        let path = std::path::Path::new("/nonexistent/airexpert/config.json");
        let c = Config::load(path);
        assert_ne!(c.machine_id, Uuid::nil());
    }

    #[test]
    fn load_corrupt_file_generates_machine_id() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, "not json {{{").unwrap();
        let c = Config::load(&path);
        assert_ne!(c.machine_id, Uuid::nil());
    }

    #[test]
    fn save_then_load_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut c = Config::default();
        c.serial_port = "/dev/tty.usbserial-9".into();
        c.machine_id = Uuid::new_v4();
        c.save(&path).unwrap();
        let loaded = Config::load(&path);
        assert_eq!(c, loaded);
    }
}

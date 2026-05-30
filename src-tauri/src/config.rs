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

    /// 從 JSON 檔載入；空的 Supabase 欄位以編譯期環境變數預設值補上。
    pub fn load(path: &Path) -> Self {
        Self::load_with_defaults(
            path,
            option_env!("AIREXPERT_SUPABASE_URL").unwrap_or(""),
            option_env!("AIREXPERT_SUPABASE_ANON_KEY").unwrap_or(""),
        )
    }

    /// 可測版本：明確傳入 Supabase 預設值。
    pub fn load_with_defaults(path: &Path, url_default: &str, key_default: &str) -> Self {
        let mut c = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Config>(&s).ok())
            .unwrap_or_else(|| {
                let mut c = Config::default();
                c.machine_id = Uuid::new_v4();
                c
            });
        if c.supabase_url.is_empty() {
            c.supabase_url = url_default.to_string();
        }
        if c.supabase_anon_key.is_empty() {
            c.supabase_anon_key = key_default.to_string();
        }
        c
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

    #[test]
    fn defaults_fill_empty_supabase_when_file_missing() {
        let path = std::path::Path::new("/nonexistent/airexpert/config.json");
        let c = Config::load_with_defaults(path, "https://demo.supabase.co", "anonkey123");
        assert_eq!(c.supabase_url, "https://demo.supabase.co");
        assert_eq!(c.supabase_anon_key, "anonkey123");
        assert_ne!(c.machine_id, Uuid::nil());
    }

    #[test]
    fn defaults_do_not_override_existing_supabase_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut saved = Config::default();
        saved.machine_id = Uuid::new_v4();
        saved.supabase_url = "https://real.supabase.co".into();
        saved.supabase_anon_key = "realkey".into();
        saved.save(&path).unwrap();
        let c = Config::load_with_defaults(&path, "https://demo.supabase.co", "anonkey123");
        assert_eq!(c.supabase_url, "https://real.supabase.co");
        assert_eq!(c.supabase_anon_key, "realkey");
    }

    #[test]
    fn defaults_fill_only_empty_fields_on_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut saved = Config::default();
        saved.machine_id = Uuid::new_v4();
        saved.serial_port = "/dev/tty.usbserial-1".into();
        saved.save(&path).unwrap();
        let c = Config::load_with_defaults(&path, "https://demo.supabase.co", "anonkey123");
        assert_eq!(c.serial_port, "/dev/tty.usbserial-1");
        assert_eq!(c.supabase_url, "https://demo.supabase.co");
        assert_eq!(c.supabase_anon_key, "anonkey123");
    }
}

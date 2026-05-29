//! 輪詢狀態機核心。process_once 為單回合純邏輯，便於測試。

use crate::buffer::Outbox;
use crate::modbus::RegisterReader;
use crate::protocol::{decode, Reading};
use crate::supabase::{reading_payload, Uploader};
use chrono::{DateTime, Utc};
use uuid::Uuid;

/// 單回合結果，供背景任務決定狀態轉移、供前端顯示。
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// 讀取+上傳皆成功。
    Uploaded(Box<Reading>),
    /// 讀取成功、上傳失敗，已落 outbox。
    Buffered(Box<Reading>),
    /// 讀取失敗。
    ReadFailed,
    /// 讀到資料但解碼失敗。
    DecodeFailed,
}

/// 執行一回合：讀取 → 解碼 → 上傳（失敗落 outbox）。
pub async fn process_once<R: RegisterReader, U: Uploader>(
    reader: &mut R,
    uploader: &U,
    outbox: &Outbox,
    machine_id: Uuid,
    now: DateTime<Utc>,
) -> Outcome {
    let regs = match reader.read_all().await {
        Ok(regs) => regs,
        Err(_) => return Outcome::ReadFailed,
    };
    let reading = match decode(&regs) {
        Ok(r) => r,
        Err(_) => return Outcome::DecodeFailed,
    };
    match uploader.upload_reading(machine_id, &reading, now).await {
        Ok(()) => Outcome::Uploaded(Box::new(reading)),
        Err(_) => {
            let body = reading_payload(machine_id, &reading, now).to_string();
            let _ = outbox.enqueue("readings", &body, &now.to_rfc3339());
            Outcome::Buffered(Box::new(reading))
        }
    }
}

/// 嘗試補傳 outbox 最舊一筆。回傳是否真的傳了一筆。
pub async fn drain_one<U: Uploader>(uploader: &U, outbox: &Outbox) -> bool {
    let Ok(Some(q)) = outbox.peek() else { return false };
    match uploader.upload_raw(&q.table_name, &q.payload).await {
        Ok(()) => {
            let _ = outbox.delete(q.id);
            true
        }
        Err(_) => false,
    }
}

/// 連續讀取失敗達此次數即觸發重連。
pub const RECONNECT_THRESHOLD: u32 = 3;

/// 依本回合結果更新「連續讀取失敗計數」，回傳新計數。
/// 讀取成功（Uploaded/Buffered/DecodeFailed 皆代表有讀到/讀通）歸零；ReadFailed +1。
pub fn next_fail_count(prev: u32, outcome: &Outcome) -> u32 {
    match outcome {
        Outcome::ReadFailed => prev + 1,
        _ => 0,
    }
}

/// 是否該重連。
pub fn should_reconnect(fail_count: u32) -> bool {
    fail_count >= RECONNECT_THRESHOLD
}

use crate::config::Config;
use crate::modbus::ModbusRtuReader;
use crate::state::{AppState, ConnState};
use crate::supabase::{Machine, SupabaseUploader};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// 背景輪詢迴圈：全自動連線/重連，每回合 emit 事件並更新狀態。
pub async fn run_pipeline(app: AppHandle, state: Arc<AppState>, cfg: Config) {
    let uploader = SupabaseUploader::new(&cfg.supabase_url, &cfg.supabase_anon_key);
    let outbox_path = app
        .path()
        .app_data_dir()
        .map(|d| d.join("outbox.sqlite").to_string_lossy().to_string())
        .unwrap_or_else(|_| "outbox.sqlite".to_string());
    if let Some(parent) = std::path::Path::new(&outbox_path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let outbox = match Outbox::open(&outbox_path, cfg.outbox_cap) {
        Ok(o) => o,
        Err(e) => {
            let _ = app.emit("log", format!("outbox 開啟失敗: {e}"));
            return;
        }
    };

    let machine = Machine {
        id: cfg.machine_id,
        name: cfg.machine_name.clone(),
        model: cfg.machine_model.clone(),
        modbus_address: cfg.modbus_address,
    };
    let mut machine_registered = uploader.ensure_machine(&machine).await.is_ok();

    let mut reader = ModbusRtuReader::new(&cfg.serial_port, cfg.modbus_address);
    let interval = Duration::from_secs(cfg.poll_interval_secs);
    let mut fail_count = 0u32;

    state.set_conn(ConnState::Connecting);
    let _ = app.emit("status", state.snapshot());

    loop {
        if !*state.running.lock().unwrap() {
            state.set_conn(ConnState::Disconnected);
            let _ = app.emit("status", state.snapshot());
            return;
        }

        // machine 列未註冊成功（例如首次啟動時離線）就重試，
        // 否則 readings 會一直觸發外鍵違規而永遠補傳失敗。
        if !machine_registered {
            machine_registered = uploader.ensure_machine(&machine).await.is_ok();
        }

        let outcome = process_once(&mut reader, &uploader, &outbox, cfg.machine_id, Utc::now()).await;
        fail_count = next_fail_count(fail_count, &outcome);

        {
            let mut s = state.status.lock().unwrap();
            match &outcome {
                Outcome::Uploaded(r) => {
                    s.conn = Some(ConnState::Polling);
                    s.latest = Some((**r).clone());
                    s.uploaded_count += 1;
                    s.last_upload_iso = Some(Utc::now().to_rfc3339());
                    s.last_error = None;
                }
                Outcome::Buffered(r) => {
                    s.conn = Some(ConnState::Polling);
                    s.latest = Some((**r).clone());
                    s.buffered_count = outbox.count().unwrap_or(s.buffered_count);
                    s.last_error = Some("上傳失敗，已暫存".into());
                }
                Outcome::DecodeFailed => s.last_error = Some("解碼失敗".into()),
                Outcome::ReadFailed => s.last_error = Some("讀取失敗".into()),
            }
            let _ = app.emit("reading", s.latest.clone());
            let _ = app.emit("status", s.clone());
        }

        if should_reconnect(fail_count) {
            state.set_conn(ConnState::Reconnecting);
            let _ = app.emit("status", state.snapshot());
            for backoff in [1u64, 2, 5, 10] {
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                if !*state.running.lock().unwrap() {
                    state.set_conn(ConnState::Disconnected);
                    let _ = app.emit("status", state.snapshot());
                    return;
                }
                let mut probe = ModbusRtuReader::new(&cfg.serial_port, cfg.modbus_address);
                if probe.read_all().await.is_ok() {
                    reader = ModbusRtuReader::new(&cfg.serial_port, cfg.modbus_address);
                    fail_count = 0;
                    break;
                }
            }
            continue;
        }

        if matches!(outcome, Outcome::Uploaded(_)) {
            if drain_one(&uploader, &outbox).await {
                let mut s = state.status.lock().unwrap();
                s.buffered_count = outbox.count().unwrap_or(s.buffered_count);
                let _ = app.emit("status", s.clone());
            }
        }

        tokio::time::sleep(interval).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modbus::ReadError;
    use crate::supabase::UploadError;
    use crate::modbus::FakeReader;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    fn ok_regs() -> Vec<u16> {
        vec![0u16; crate::protocol::REGISTER_COUNT as usize]
    }

    // 可設定成功/失敗的假上傳器，並記錄呼叫次數。
    struct FakeUploader {
        fail: bool,
        reading_calls: Mutex<u32>,
        raw_calls: Mutex<u32>,
    }
    impl FakeUploader {
        fn new(fail: bool) -> Self {
            Self { fail, reading_calls: Mutex::new(0), raw_calls: Mutex::new(0) }
        }
    }
    #[async_trait::async_trait]
    impl Uploader for FakeUploader {
        async fn ensure_machine(&self, _m: &crate::supabase::Machine) -> Result<(), UploadError> {
            Ok(())
        }
        async fn upload_reading(
            &self,
            _id: Uuid,
            _r: &Reading,
            _ts: DateTime<Utc>,
        ) -> Result<(), UploadError> {
            *self.reading_calls.lock().unwrap() += 1;
            if self.fail {
                Err(UploadError::Transport("離線".into()))
            } else {
                Ok(())
            }
        }
        async fn upload_raw(&self, _t: &str, _b: &str) -> Result<(), UploadError> {
            *self.raw_calls.lock().unwrap() += 1;
            if self.fail {
                Err(UploadError::Transport("離線".into()))
            } else {
                Ok(())
            }
        }
    }

    fn reader(items: Vec<Result<Vec<u16>, ReadError>>) -> FakeReader {
        FakeReader { responses: VecDeque::from(items) }
    }

    #[tokio::test]
    async fn success_path_uploads_and_buffers_nothing() {
        let mut r = reader(vec![Ok(ok_regs())]);
        let up = FakeUploader::new(false);
        let ob = Outbox::open(":memory:", 100).unwrap();
        let out = process_once(&mut r, &up, &ob, Uuid::new_v4(), Utc::now()).await;
        assert!(matches!(out, Outcome::Uploaded(_)));
        assert_eq!(ob.count().unwrap(), 0);
        assert_eq!(*up.reading_calls.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn upload_failure_buffers_to_outbox() {
        let mut r = reader(vec![Ok(ok_regs())]);
        let up = FakeUploader::new(true);
        let ob = Outbox::open(":memory:", 100).unwrap();
        let out = process_once(&mut r, &up, &ob, Uuid::new_v4(), Utc::now()).await;
        assert!(matches!(out, Outcome::Buffered(_)));
        assert_eq!(ob.count().unwrap(), 1);
    }

    #[tokio::test]
    async fn read_failure_returns_readfailed_and_buffers_nothing() {
        let mut r = reader(vec![Err(ReadError::Read("逾時".into()))]);
        let up = FakeUploader::new(false);
        let ob = Outbox::open(":memory:", 100).unwrap();
        let out = process_once(&mut r, &up, &ob, Uuid::new_v4(), Utc::now()).await;
        assert_eq!(out, Outcome::ReadFailed);
        assert_eq!(ob.count().unwrap(), 0);
    }

    #[tokio::test]
    async fn drain_one_uploads_and_removes_when_online() {
        let ob = Outbox::open(":memory:", 100).unwrap();
        ob.enqueue("readings", "{}", "t1").unwrap();
        let up = FakeUploader::new(false);
        assert!(drain_one(&up, &ob).await);
        assert_eq!(ob.count().unwrap(), 0);
        assert_eq!(*up.raw_calls.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn decode_failure_returns_decodefailed_and_buffers_nothing() {
        let mut r = reader(vec![Ok(vec![0u16; 5])]); // 太短 → 解碼失敗
        let up = FakeUploader::new(false);
        let ob = Outbox::open(":memory:", 100).unwrap();
        let out = process_once(&mut r, &up, &ob, Uuid::new_v4(), Utc::now()).await;
        assert_eq!(out, Outcome::DecodeFailed);
        assert_eq!(ob.count().unwrap(), 0);
    }

    #[tokio::test]
    async fn drain_one_keeps_row_when_offline() {
        let ob = Outbox::open(":memory:", 100).unwrap();
        ob.enqueue("readings", "{}", "t1").unwrap();
        let up = FakeUploader::new(true);
        assert!(!drain_one(&up, &ob).await);
        assert_eq!(ob.count().unwrap(), 1);
    }

    #[tokio::test]
    async fn drain_one_noop_when_empty() {
        let ob = Outbox::open(":memory:", 100).unwrap();
        let up = FakeUploader::new(false);
        assert!(!drain_one(&up, &ob).await);
    }

    #[test]
    fn fail_count_increments_on_read_failure() {
        assert_eq!(next_fail_count(0, &Outcome::ReadFailed), 1);
        assert_eq!(next_fail_count(2, &Outcome::ReadFailed), 3);
    }

    #[test]
    fn fail_count_resets_on_any_read_success() {
        let r = Box::new(crate::protocol::decode(&ok_regs()).unwrap());
        assert_eq!(next_fail_count(2, &Outcome::Uploaded(r.clone())), 0);
        assert_eq!(next_fail_count(2, &Outcome::Buffered(r)), 0);
        assert_eq!(next_fail_count(2, &Outcome::DecodeFailed), 0);
    }

    #[test]
    fn reconnect_only_after_threshold() {
        assert!(!should_reconnect(2));
        assert!(should_reconnect(3));
    }
}

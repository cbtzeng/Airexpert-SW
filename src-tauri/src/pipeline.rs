//! 輪詢狀態機核心。process_once 為單回合純邏輯，便於測試。

use crate::buffer::Outbox;
use crate::modbus::{ReadError, RegisterReader};
use crate::protocol::{decode, Reading};
use crate::supabase::{reading_payload, UploadError, Uploader};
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

#[cfg(test)]
mod tests {
    use super::*;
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
}

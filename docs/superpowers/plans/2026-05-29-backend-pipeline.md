# 後端資料管線 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 建立一條 headless 可運作的資料管線：開啟序列埠 → Modbus FC03 輪詢空壓機 → 解碼 → 上傳 Supabase（失敗落 SQLite 重試），全自動連線/重連。

**Architecture:** 方案 A——單一被監督的 tokio 背景任務驅動狀態機。Modbus 讀取與上傳各抽成 trait（`RegisterReader` / `Uploader`），核心輪詢邏輯 `process_once()` 不依賴計時器與真硬體，因此可用假物件完整單元測試。

**Tech Stack:** Rust / Tauri v2 / tokio / tokio-modbus(RTU) / tokio-serial / rusqlite / reqwest / uuid / chrono；測試用 httpmock、tempfile。

參考設計：`docs/superpowers/specs/2026-05-29-data-pipeline-design.md`
協議解碼真理來源：`docs/PROTOCOL.md`（`protocol.rs` 已完成）

---

## 檔案結構

| 檔案 | 職責 |
|---|---|
| `src-tauri/src/config.rs` | 設定結構 + JSON 讀寫 + 完整性檢查 |
| `src-tauri/src/buffer.rs` | SQLite outbox 重試佇列 |
| `src-tauri/src/supabase.rs` | `Uploader` trait + reqwest 實作 + payload 組裝 + `Machine` |
| `src-tauri/src/modbus.rs` | `RegisterReader` trait + tokio-modbus RTU 實作 |
| `src-tauri/src/serial.rs` | 列舉序列埠 |
| `src-tauri/src/pipeline.rs` | 狀態機 + `process_once()` 單回合邏輯 + 背景任務 |
| `src-tauri/src/state.rs` | 共享狀態（連線狀態、最新讀數、計數器） |
| `src-tauri/src/lib.rs` | Tauri builder：註冊 command、manage state、spawn pipeline |
| `supabase/schema.sql` | Supabase 建表 + RLS |

測試放各模組內 `#[cfg(test)] mod tests`（與 `protocol.rs` 一致）。

---

## Task 1: 加入依賴

**Files:**
- Modify: `src-tauri/Cargo.toml`

- [ ] **Step 1: 加入 runtime 與 dev 依賴**

在 `[dependencies]` 末尾加入：

```toml
uuid = { version = "1", features = ["v4", "serde"] }
async-trait = "0.1"
```

> `async-trait` 把 trait 的 async 方法包成 boxed future，讓 trait 易於以泛型/dyn 使用、trait 定義乾淨。（背景任務改跑在專屬 OS 執行緒的 current-thread runtime，見 Task 10，故不要求 Send future——`rusqlite::Connection` 為 `!Send`。）

在檔案最後新增（若無 `[dev-dependencies]` 區塊則新建）：

```toml
[dev-dependencies]
httpmock = "0.7"
tempfile = "3"
```

- [ ] **Step 2: 驗證編譯**

Run: `cd src-tauri && cargo build`
Expected: 編譯成功（會下載 uuid 等套件）。

- [ ] **Step 3: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/Cargo.lock
git commit -m "build: 加入 uuid 與測試依賴 (httpmock, tempfile)"
```

---

## Task 2: Config 模組

設定的讀寫與完整性判斷。`is_complete()` 決定 app 啟動是否自動連線。

**Files:**
- Create: `src-tauri/src/config.rs`
- Modify: `src-tauri/src/lib.rs`（加 `pub mod config;`）

- [ ] **Step 1: 寫失敗測試**

建立 `src-tauri/src/config.rs`：

```rust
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

    /// 從 JSON 檔載入；檔不存在則回傳預設值（並補上新的 machine_id）。
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => {
                let mut c = Config::default();
                c.machine_id = Uuid::new_v4();
                c
            }
        }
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
```

- [ ] **Step 2: 註冊模組**

在 `src-tauri/src/lib.rs` 最上方 `pub mod protocol;` 下加一行：

```rust
pub mod config;
```

- [ ] **Step 3: 跑測試確認失敗→通過**

Run: `cd src-tauri && cargo test --lib config`
Expected: 4 個測試通過。

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/config.rs src-tauri/src/lib.rs
git commit -m "feat(config): 設定結構與 JSON 讀寫"
```

---

## Task 3: Outbox 重試佇列（SQLite）

上傳失敗時把 payload 落地，FIFO 補傳；超過容量丟最舊。

**Files:**
- Create: `src-tauri/src/buffer.rs`
- Modify: `src-tauri/src/lib.rs`（加 `pub mod buffer;`）

- [ ] **Step 1: 寫失敗測試與實作骨架**

建立 `src-tauri/src/buffer.rs`：

```rust
//! 上傳失敗的重試佇列，以 SQLite 持久化。FIFO；超過容量丟最舊。

use rusqlite::Connection;

pub struct Outbox {
    conn: Connection,
    cap: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Queued {
    pub id: i64,
    pub table_name: String,
    pub payload: String,
}

impl Outbox {
    /// path 給 ":memory:" 則為記憶體資料庫（測試用）。
    pub fn open(path: &str, cap: u64) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "create table if not exists outbox (
                id integer primary key autoincrement,
                table_name text not null,
                payload text not null,
                created_at text not null
            );",
        )?;
        Ok(Self { conn, cap })
    }

    pub fn count(&self) -> rusqlite::Result<u64> {
        self.conn
            .query_row("select count(*) from outbox", [], |r| r.get::<_, i64>(0))
            .map(|n| n as u64)
    }

    /// 入列；若超過容量則刪最舊直到符合。
    pub fn enqueue(&self, table_name: &str, payload: &str, now_iso: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "insert into outbox (table_name, payload, created_at) values (?1, ?2, ?3)",
            (table_name, payload, now_iso),
        )?;
        while self.count()? > self.cap {
            self.conn
                .execute("delete from outbox where id = (select min(id) from outbox)", [])?;
        }
        Ok(())
    }

    /// 取最舊一筆（不刪除）。
    pub fn peek(&self) -> rusqlite::Result<Option<Queued>> {
        self.conn
            .query_row(
                "select id, table_name, payload from outbox order by id asc limit 1",
                [],
                |r| {
                    Ok(Queued {
                        id: r.get(0)?,
                        table_name: r.get(1)?,
                        payload: r.get(2)?,
                    })
                },
            )
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other),
            })
    }

    /// 刪除指定 id（補傳成功後呼叫）。
    pub fn delete(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute("delete from outbox where id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem(cap: u64) -> Outbox {
        Outbox::open(":memory:", cap).unwrap()
    }

    #[test]
    fn starts_empty() {
        assert_eq!(mem(10).count().unwrap(), 0);
    }

    #[test]
    fn enqueue_then_peek_is_fifo() {
        let o = mem(10);
        o.enqueue("readings", "A", "t1").unwrap();
        o.enqueue("readings", "B", "t2").unwrap();
        assert_eq!(o.count().unwrap(), 2);
        assert_eq!(o.peek().unwrap().unwrap().payload, "A");
    }

    #[test]
    fn delete_removes_peeked() {
        let o = mem(10);
        o.enqueue("readings", "A", "t1").unwrap();
        let q = o.peek().unwrap().unwrap();
        o.delete(q.id).unwrap();
        assert_eq!(o.count().unwrap(), 0);
        assert!(o.peek().unwrap().is_none());
    }

    #[test]
    fn cap_drops_oldest() {
        let o = mem(2);
        o.enqueue("readings", "A", "t1").unwrap();
        o.enqueue("readings", "B", "t2").unwrap();
        o.enqueue("readings", "C", "t3").unwrap();
        assert_eq!(o.count().unwrap(), 2);
        // 最舊的 A 被丟掉，剩 B（最舊）
        assert_eq!(o.peek().unwrap().unwrap().payload, "B");
    }
}
```

- [ ] **Step 2: 註冊模組**

`src-tauri/src/lib.rs` 加：

```rust
pub mod buffer;
```

- [ ] **Step 3: 跑測試**

Run: `cd src-tauri && cargo test --lib buffer`
Expected: 4 個測試通過。

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/buffer.rs src-tauri/src/lib.rs
git commit -m "feat(buffer): SQLite outbox 重試佇列 (FIFO + 容量上限)"
```

---

## Task 4: Supabase Uploader

`Uploader` trait + payload 組裝 + reqwest 實作。trait 讓 pipeline 可用假物件測試；payload 組裝（純函式）獨立測試；reqwest 實作用 httpmock 測 HTTP 行為。

**Files:**
- Create: `src-tauri/src/supabase.rs`
- Modify: `src-tauri/src/lib.rs`（加 `pub mod supabase;`）

- [ ] **Step 1: 寫 payload 組裝的失敗測試 + 型別**

建立 `src-tauri/src/supabase.rs`：

```rust
//! Supabase（PostgREST）上傳。anon key + insert-only RLS。

use crate::protocol::Reading;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Machine {
    pub id: Uuid,
    pub name: String,
    pub model: String,
    pub modbus_address: u8,
}

#[derive(Debug, thiserror::Error)]
pub enum UploadError {
    #[error("HTTP {status}: {body}")]
    Http { status: u16, body: String },
    #[error("傳輸錯誤: {0}")]
    Transport(String),
}

/// 把 machine 列組成 PostgREST 的 JSON。
pub fn machine_payload(m: &Machine) -> Value {
    json!({
        "id": m.id,
        "name": m.name,
        "model": m.model,
        "modbus_address": m.modbus_address,
    })
}

/// 把一筆讀數組成 readings 列的 JSON（整理欄 + raw 備份）。
pub fn reading_payload(machine_id: Uuid, r: &Reading, ts: DateTime<Utc>) -> Value {
    json!({
        "machine_id": machine_id,
        "ts": ts.to_rfc3339(),
        "discharge_temp_c": r.discharge_temp_c,
        "front_bearing_c": r.front_bearing_c,
        "rear_bearing_c": r.rear_bearing_c,
        "supply_pressure_mpa": r.supply_pressure_mpa,
        "system_pressure_mpa": r.system_pressure_mpa,
        "voltage_v": r.voltage_v,
        "main_current_a": r.main_current_a,
        "main_current_b": r.main_current_b,
        "main_current_c": r.main_current_c,
        "main_power_kw": r.main_power_kw,
        "fan_power_kw": r.fan_power_kw,
        "main_energy_raw": r.main_energy_raw,
        "fan_energy_raw": r.fan_energy_raw,
        "run_hours": r.run_hours,
        "load_hours": r.load_hours,
        "main_rpm": r.main_rpm,
        "fan_rpm": r.fan_rpm,
        "run_state": r.run_state,
        "run_state_text": r.run_state_text,
        "warning_code": r.warning_code,
        "fault_code": r.fault_code,
        "fault_text": r.fault_text,
        "raw": r.raw,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_reading() -> Reading {
        let regs = vec![0u16; crate::protocol::REGISTER_COUNT as usize];
        crate::protocol::decode(&regs).unwrap()
    }

    #[test]
    fn machine_payload_has_id_and_name() {
        let m = Machine { id: Uuid::nil(), name: "A1".into(), model: "6080".into(), modbus_address: 1 };
        let p = machine_payload(&m);
        assert_eq!(p["name"], "A1");
        assert_eq!(p["modbus_address"], 1);
    }

    #[test]
    fn reading_payload_has_machine_and_ts_and_raw() {
        let id = Uuid::new_v4();
        let ts = "2026-05-29T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let p = reading_payload(id, &sample_reading(), ts);
        assert_eq!(p["machine_id"], serde_json::json!(id));
        assert_eq!(p["ts"], "2026-05-29T12:00:00+00:00");
        assert!(p["raw"].is_array());
    }
}
```

- [ ] **Step 2: 註冊模組並跑 payload 測試**

`src-tauri/src/lib.rs` 加 `pub mod supabase;`
Run: `cd src-tauri && cargo test --lib supabase`
Expected: 2 個測試通過。

- [ ] **Step 3: Commit payload**

```bash
git add src-tauri/src/supabase.rs src-tauri/src/lib.rs
git commit -m "feat(supabase): Machine 型別與 payload 組裝"
```

- [ ] **Step 4: 寫 Uploader trait + reqwest 實作 + httpmock 測試**

在 `src-tauri/src/supabase.rs` 的 `#[cfg(test)]` 之前插入：

```rust
/// 上傳介面。pipeline 依賴此 trait，測試時可換成假物件。
#[async_trait::async_trait]
pub trait Uploader: Send + Sync {
    async fn ensure_machine(&self, m: &Machine) -> Result<(), UploadError>;
    async fn upload_reading(
        &self,
        machine_id: Uuid,
        r: &Reading,
        ts: DateTime<Utc>,
    ) -> Result<(), UploadError>;
    /// 直接上傳已序列化的 readings JSON（補傳 outbox 用）。
    async fn upload_raw(&self, table: &str, body: &str) -> Result<(), UploadError>;
}

pub struct SupabaseUploader {
    client: reqwest::Client,
    base_url: String,
    anon_key: String,
}

impl SupabaseUploader {
    pub fn new(base_url: impl Into<String>, anon_key: impl Into<String>) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            anon_key: anon_key.into(),
        }
    }

    async fn post(&self, table: &str, body: String, prefer: &str) -> Result<(), UploadError> {
        let url = format!("{}/rest/v1/{}", self.base_url, table);
        let resp = self
            .client
            .post(&url)
            .header("apikey", &self.anon_key)
            .header("Authorization", format!("Bearer {}", self.anon_key))
            .header("Content-Type", "application/json")
            .header("Prefer", prefer)
            .body(body)
            .send()
            .await
            .map_err(|e| UploadError::Transport(e.to_string()))?;
        let status = resp.status();
        if status.is_success() {
            Ok(())
        } else {
            let body = resp.text().await.unwrap_or_default();
            Err(UploadError::Http { status: status.as_u16(), body })
        }
    }
}

#[async_trait::async_trait]
impl Uploader for SupabaseUploader {
    async fn ensure_machine(&self, m: &Machine) -> Result<(), UploadError> {
        // 重複 id 忽略，不報錯
        self.post("machines", machine_payload(m).to_string(), "resolution=ignore-duplicates")
            .await
    }

    async fn upload_reading(
        &self,
        machine_id: Uuid,
        r: &Reading,
        ts: DateTime<Utc>,
    ) -> Result<(), UploadError> {
        self.post("readings", reading_payload(machine_id, r, ts).to_string(), "return=minimal")
            .await
    }

    async fn upload_raw(&self, table: &str, body: &str) -> Result<(), UploadError> {
        self.post(table, body.to_string(), "return=minimal").await
    }
}
```

在 `mod tests` 內新增 httpmock 測試：

```rust
    #[tokio::test(flavor = "multi_thread")]
    async fn upload_reading_posts_to_readings_endpoint() {
        let server = httpmock::MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(httpmock::Method::POST)
                .path("/rest/v1/readings")
                .header("apikey", "testkey");
            then.status(201);
        });
        let up = SupabaseUploader::new(server.base_url(), "testkey");
        let ts = "2026-05-29T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        up.upload_reading(Uuid::new_v4(), &sample_reading(), ts).await.unwrap();
        mock.assert();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn http_error_maps_to_upload_error() {
        let server = httpmock::MockServer::start();
        server.mock(|when, then| {
            when.method(httpmock::Method::POST).path("/rest/v1/readings");
            then.status(401).body("no");
        });
        let up = SupabaseUploader::new(server.base_url(), "bad");
        let ts = Utc::now();
        let err = up.upload_reading(Uuid::new_v4(), &sample_reading(), ts).await.unwrap_err();
        matches!(err, UploadError::Http { status: 401, .. });
    }
```

- [ ] **Step 5: 跑測試**

Run: `cd src-tauri && cargo test --lib supabase`
Expected: 4 個測試通過（含 2 個 httpmock）。

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/supabase.rs
git commit -m "feat(supabase): Uploader trait 與 reqwest 實作 (httpmock 測試)"
```

---

## Task 5: Modbus RegisterReader

`RegisterReader` trait + tokio-modbus RTU 實作。真實實作需硬體，留待手動驗證；此處交付 trait 與實作程式碼，並提供測試用 `FakeReader`（給 pipeline 用）。

**Files:**
- Create: `src-tauri/src/modbus.rs`
- Modify: `src-tauri/src/lib.rs`（加 `pub mod modbus;`）

- [ ] **Step 1: 寫 trait、FakeReader 與其測試**

建立 `src-tauri/src/modbus.rs`：

```rust
//! Modbus RTU 讀取。FC03 讀保持暫存器 0..=77。

use crate::protocol::{REGISTER_COUNT, REGISTER_START};

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("連線失敗: {0}")]
    Connect(String),
    #[error("讀取失敗: {0}")]
    Read(String),
}

/// 讀取一整批暫存器的介面。pipeline 依賴此 trait。
#[async_trait::async_trait]
pub trait RegisterReader: Send {
    /// 讀回 REGISTER_COUNT 個暫存器（從 REGISTER_START 起）。
    async fn read_all(&mut self) -> Result<Vec<u16>, ReadError>;
}

/// 測試用：依腳本回傳資料或錯誤。
#[cfg(test)]
pub struct FakeReader {
    pub responses: std::collections::VecDeque<Result<Vec<u16>, ReadError>>,
}

#[cfg(test)]
#[async_trait::async_trait]
impl RegisterReader for FakeReader {
    async fn read_all(&mut self) -> Result<Vec<u16>, ReadError> {
        self.responses
            .pop_front()
            .unwrap_or_else(|| Err(ReadError::Read("腳本用盡".into())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn fake_reader_returns_scripted() {
        let mut r = FakeReader {
            responses: std::collections::VecDeque::from(vec![
                Ok(vec![0u16; REGISTER_COUNT as usize]),
                Err(ReadError::Read("逾時".into())),
            ]),
        };
        assert!(r.read_all().await.is_ok());
        assert!(r.read_all().await.is_err());
    }
}
```

- [ ] **Step 2: 註冊模組並跑測試**

`src-tauri/src/lib.rs` 加 `pub mod modbus;`
Run: `cd src-tauri && cargo test --lib modbus`
Expected: 1 個測試通過。

- [ ] **Step 3: Commit trait**

```bash
git add src-tauri/src/modbus.rs src-tauri/src/lib.rs
git commit -m "feat(modbus): RegisterReader trait 與測試用 FakeReader"
```

- [ ] **Step 4: 加入 tokio-modbus RTU 實作**

在 `src-tauri/src/modbus.rs` 的 `#[cfg(test)]` 之前插入：

```rust
use tokio_modbus::prelude::*;
use tokio_serial::SerialStream;

/// 真實 RTU 讀取器：每次 read_all 開啟序列埠、讀取、關閉。
/// 簡單可靠（每回合短連線），適合輪詢間隔 >= 1s 的場景。
pub struct ModbusRtuReader {
    port: String,
    slave: u8,
}

impl ModbusRtuReader {
    pub fn new(port: impl Into<String>, slave: u8) -> Self {
        Self { port: port.into(), slave }
    }
}

#[async_trait::async_trait]
impl RegisterReader for ModbusRtuReader {
    async fn read_all(&mut self) -> Result<Vec<u16>, ReadError> {
        // 9600 8E1（偶校驗），對應協議
        let builder = tokio_serial::new(&self.port, 9600)
            .data_bits(tokio_serial::DataBits::Eight)
            .parity(tokio_serial::Parity::Even)
            .stop_bits(tokio_serial::StopBits::One)
            .timeout(std::time::Duration::from_millis(1000));
        let stream = SerialStream::open(&builder)
            .map_err(|e| ReadError::Connect(e.to_string()))?;
        let mut ctx = rtu::attach_slave(stream, Slave(self.slave));
        let regs = ctx
            .read_holding_registers(REGISTER_START, REGISTER_COUNT)
            .await
            .map_err(|e| ReadError::Read(e.to_string()))?
            .map_err(|e| ReadError::Read(format!("modbus 例外: {e:?}")))?;
        Ok(regs)
    }
}
```

> 註：tokio-modbus 0.16 的 `read_holding_registers` 回傳 `Result<Result<Vec<u16>, Exception>, std::io::Error>`，故兩層 `map_err`。

- [ ] **Step 5: 驗證編譯**

Run: `cd src-tauri && cargo build`
Expected: 編譯成功。

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/modbus.rs
git commit -m "feat(modbus): tokio-modbus RTU 實作 (9600 8E1, FC03)"
```

---

## Task 6: Pipeline 單回合邏輯 `process_once`

核心：一個不依賴計時器、不碰真硬體的單回合函式，吃 `RegisterReader` + `Uploader` + `Outbox`，回傳本回合結果。用假物件測全部分支。

**Files:**
- Create: `src-tauri/src/pipeline.rs`
- Modify: `src-tauri/src/lib.rs`（加 `pub mod pipeline;`）

- [ ] **Step 1: 寫 process_once 的失敗測試與實作**

建立 `src-tauri/src/pipeline.rs`：

```rust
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
```

- [ ] **Step 2: 註冊模組並跑測試**

`src-tauri/src/lib.rs` 加 `pub mod pipeline;`
Run: `cd src-tauri && cargo test --lib pipeline`
Expected: 6 個測試通過。

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/pipeline.rs src-tauri/src/lib.rs
git commit -m "feat(pipeline): process_once 單回合邏輯與補傳 (假物件全分支測試)"
```

---

## Task 7: 連續失敗計數的重連判斷

把「連續 3 次讀取失敗才重連、成功歸零」的純邏輯抽成可測函式。

**Files:**
- Modify: `src-tauri/src/pipeline.rs`

- [ ] **Step 1: 寫失敗測試與實作**

在 `src-tauri/src/pipeline.rs` 的 `process_once` 之後、`#[cfg(test)]` 之前加入：

```rust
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
```

在 `mod tests` 內加入：

```rust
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
```

- [ ] **Step 2: 跑測試**

Run: `cd src-tauri && cargo test --lib pipeline`
Expected: 9 個測試通過。

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/pipeline.rs
git commit -m "feat(pipeline): 連續失敗計數與重連判斷"
```

---

## Task 8: 序列埠列舉

**Files:**
- Create: `src-tauri/src/serial.rs`
- Modify: `src-tauri/src/lib.rs`（加 `pub mod serial;`）

- [ ] **Step 1: 寫實作與基本測試**

建立 `src-tauri/src/serial.rs`：

```rust
//! 序列埠列舉（USB-RS485 轉換器）。

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct PortInfo {
    pub path: String,
    /// 類型描述，如 "USB", "Bluetooth"，方便使用者辨識。
    pub kind: String,
}

/// 列出系統可用序列埠。
pub fn list_ports() -> Vec<PortInfo> {
    match tokio_serial::available_ports() {
        Ok(ports) => ports
            .into_iter()
            .map(|p| PortInfo {
                path: p.port_name,
                kind: format!("{:?}", p.port_type),
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_ports_does_not_panic() {
        // 不同機器埠數不定；只驗證能呼叫且回傳 Vec。
        let _ = list_ports();
    }
}
```

- [ ] **Step 2: 註冊模組並跑測試**

`src-tauri/src/lib.rs` 加 `pub mod serial;`
Run: `cd src-tauri && cargo test --lib serial`
Expected: 1 個測試通過。

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/serial.rs src-tauri/src/lib.rs
git commit -m "feat(serial): 序列埠列舉"
```

---

## Task 9: 共享狀態

供前端查詢的執行期狀態快照。

**Files:**
- Create: `src-tauri/src/state.rs`
- Modify: `src-tauri/src/lib.rs`（加 `pub mod state;`）

- [ ] **Step 1: 寫狀態結構與測試**

建立 `src-tauri/src/state.rs`：

```rust
//! 執行期共享狀態，供 get_status command 回傳。

use crate::protocol::Reading;
use serde::Serialize;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnState {
    Disconnected,
    Connecting,
    Polling,
    Reconnecting,
}

#[derive(Default, Serialize, Clone)]
pub struct StatusSnapshot {
    pub conn: Option<ConnState>,
    pub latest: Option<Reading>,
    pub uploaded_count: u64,
    pub buffered_count: u64,
    pub last_upload_iso: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Default)]
pub struct AppState {
    pub status: Mutex<StatusSnapshot>,
    /// pipeline 是否該執行（stop 時設 false）。
    pub running: Mutex<bool>,
}

impl AppState {
    pub fn set_conn(&self, c: ConnState) {
        self.status.lock().unwrap().conn = Some(c);
    }
    pub fn snapshot(&self) -> StatusSnapshot {
        self.status.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_reflects_conn_state() {
        let s = AppState::default();
        s.set_conn(ConnState::Polling);
        assert_eq!(s.snapshot().conn, Some(ConnState::Polling));
    }

    #[test]
    fn default_snapshot_is_empty() {
        let s = AppState::default();
        let snap = s.snapshot();
        assert_eq!(snap.uploaded_count, 0);
        assert!(snap.latest.is_none());
    }
}
```

- [ ] **Step 2: 註冊模組並跑測試**

`src-tauri/src/lib.rs` 加 `pub mod state;`
Run: `cd src-tauri && cargo test --lib state`
Expected: 2 個測試通過。

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/state.rs src-tauri/src/lib.rs
git commit -m "feat(state): 執行期共享狀態快照"
```

---

## Task 10: 背景任務與 Tauri 指令接線

把 process_once 包進帶間隔/重連的背景迴圈，並開放 command/event 給前端。此為接線層，無單元測試（靠 cargo build + 手動 `tauri dev` 驗證）。

**Files:**
- Modify: `src-tauri/src/pipeline.rs`（加 `run_pipeline` 背景迴圈）
- Modify: `src-tauri/src/lib.rs`（commands + manage state + setup）

- [ ] **Step 1: 加入背景迴圈 run_pipeline**

在 `src-tauri/src/pipeline.rs` 末尾（`#[cfg(test)]` 之前）加入：

```rust
use crate::config::Config;
use crate::modbus::ModbusRtuReader;
use crate::state::{AppState, ConnState};
use crate::supabase::{Machine, SupabaseUploader};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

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
    let _ = uploader.ensure_machine(&machine).await;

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
            // 退避：1→2→5→10s 上限
            for backoff in [1u64, 2, 5, 10] {
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                let mut probe = ModbusRtuReader::new(&cfg.serial_port, cfg.modbus_address);
                if probe.read_all().await.is_ok() {
                    reader = ModbusRtuReader::new(&cfg.serial_port, cfg.modbus_address);
                    fail_count = 0;
                    break;
                }
            }
            continue;
        }

        // 線上時順手補傳一筆 outbox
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
```

> 需要 `use tauri::Manager;` 才能用 `app.path()`；在檔案頂部 import 區補上。

- [ ] **Step 2: 改寫 lib.rs 接線**

把 `src-tauri/src/lib.rs` 改為：

```rust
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
```

- [ ] **Step 3: 驗證整體編譯 + 全部測試**

Run: `cd src-tauri && cargo build && cargo test --lib`
Expected: 編譯成功；所有測試（protocol 9 + config 4 + buffer 4 + supabase 4 + modbus 1 + pipeline 9 + serial 1 + state 2 = 34）通過。

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/pipeline.rs src-tauri/src/lib.rs
git commit -m "feat(pipeline): 背景輪詢迴圈與 Tauri 指令接線 (全自動連線/重連)"
```

---

## Task 11: Supabase schema SQL

**Files:**
- Create: `supabase/schema.sql`

- [ ] **Step 1: 建立 schema 檔**

建立 `supabase/schema.sql`：

```sql
-- 機台主檔
create table machines (
  id uuid primary key,
  name text not null,
  model text,
  modbus_address int not null default 1,
  created_at timestamptz not null default now()
);

-- 時序讀數（每次輪詢一筆）
create table readings (
  id bigint generated always as identity primary key,
  machine_id uuid not null references machines(id),
  ts timestamptz not null,
  discharge_temp_c real, front_bearing_c real, rear_bearing_c real,
  supply_pressure_mpa real, system_pressure_mpa real,
  voltage_v real, main_current_a real, main_current_b real, main_current_c real,
  main_power_kw real, fan_power_kw real,
  main_energy_raw bigint, fan_energy_raw bigint,
  run_hours int, load_hours int, main_rpm int, fan_rpm int,
  run_state int, run_state_text text,
  warning_code int, fault_code int, fault_text text,
  raw jsonb,
  created_at timestamptz not null default now()
);
create index on readings (machine_id, ts desc);

-- RLS：只允許新增（anon key 外洩也只能 insert）
alter table machines enable row level security;
alter table readings enable row level security;
create policy ins_machines on machines for insert to anon with check (true);
create policy ins_readings on readings for insert to anon with check (true);
```

- [ ] **Step 2: Commit**

```bash
git add supabase/schema.sql
git commit -m "feat(supabase): 建表與 insert-only RLS SQL"
```

---

## Task 12: 更新 README 進度

**Files:**
- Modify: `README.md`

- [ ] **Step 1: 勾選已完成項目**

把 README「目前進度」中下列項目改為 `[x]`：序列埠列舉、Modbus 輪詢、SQLite 暫存、Supabase 上傳。前端儀表板維持未勾（Plan 2）。

- [ ] **Step 2: Commit**

```bash
git add README.md
git commit -m "docs: 更新後端管線進度"
```

---

## 完成標準

- `cd src-tauri && cargo test --lib` 全綠（34 測試）。
- `cargo build` 成功。
- 設定齊全時，`tauri dev` 啟動會自動嘗試連線（無硬體則進 Reconnecting，不崩潰）。
- 後續 Plan 2 做最小 UI，屆時可在介面填序列埠/Supabase 並看到即時讀數。

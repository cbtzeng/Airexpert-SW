# 設計：資料採集與上傳管線（+ 最小 UI）

- 日期：2026-05-29
- 範圍：serial 列舉/連線 → Modbus 輪詢 → decode → Supabase 上傳（失敗落 SQLite 重試）+ 最小操作 UI
- 機型：6080 / 6090 空壓機（單台，地址 1；架構保留多台擴充）
- 前置：協議解碼模組 `src-tauri/src/protocol.rs` 已完成（9 個單元測試通過）

## 1. 決策摘要（brainstorming 結論）

| 決策 | 結果 |
|---|---|
| 節奏 | **輪詢即上傳**（一筆一筆）；上傳失敗才落 SQLite 重試 |
| 上傳欄位 | 整理欄 + 原始 `raw` jsonb 備份 |
| 生命週期 | **全自動**（啟動自動連線/輪詢；斷線退避自動重連） |
| 金鑰 | **anon key + 只允許 insert 的 RLS** |
| 後端架構 | **方案 A**：單一被監督的 tokio 背景任務 + 狀態機 |

## 2. 模組結構與元件邊界

關鍵設計：把 Modbus 讀取與上傳各抽成 **trait**，使 pipeline 邏輯能用假物件測試（不碰真硬體/真網路）。

```
src-tauri/src/
├ protocol.rs   ✅ 暫存器解碼 + 代碼表（已完成）
├ serial.rs     列舉序列埠；開啟 9600 8E1
├ modbus.rs     trait RegisterReader + 真實實作（tokio-modbus RTU，FC03 讀 reg 0..=77）
├ supabase.rs   trait Uploader + 真實實作（reqwest POST 到 PostgREST）
├ buffer.rs     SQLite outbox：enqueue / drain（失敗重試佇列）
├ config.rs     設定結構 + 讀寫（Tauri 設定目錄 config.json）
├ pipeline.rs   被監督背景任務 + 狀態機（使用上述兩個 trait）
├ state.rs      共享狀態（Mutex）：連線狀態、最新讀數、計數器
└ lib.rs        Tauri builder：註冊 command、manage state、啟動 pipeline
```

### Trait 邊界
```rust
// modbus.rs
trait RegisterReader {
    async fn read_all(&mut self) -> Result<Vec<u16>, ReadError>; // reg 0..=77
}

// supabase.rs
trait Uploader {
    async fn ensure_machine(&self, m: &Machine) -> Result<(), UploadError>;
    async fn upload_reading(&self, machine_id: Uuid, r: &Reading, ts: DateTime<Utc>)
        -> Result<(), UploadError>;
}
```

### 前端 ↔ 後端介面
- **Command（前端→Rust）**：`list_serial_ports`、`get_config`/`set_config`、`get_status`、`start_pipeline`/`stop_pipeline`、`test_supabase`
- **Event（Rust→前端）**：`reading`（最新讀數）、`status`（連線/上傳狀態）、`log`（事件訊息）

## 3. 資料流與狀態機

### 啟動
```
App 啟動 → 載入 config
  ├ 設定完整 → spawn pipeline → 進 Connecting
  └ 設定不全 → 停在 Disconnected，等使用者填好設定按儲存
```

### 狀態機
```
Disconnected ──start──► Connecting ──成功──► Polling
     ▲                      │                  │
     │                   失敗│         讀取/上傳 │
     │                      ▼                  │
     └──────────────  Reconnecting ◄連續3次讀取失敗┘
                    (退避 1→2→5→10s 上限)
```

### 輪詢迴圈（每隔 `poll_interval_secs`）
```
read_all(reg 0..=77)  ──連續 3 次失敗──►  Reconnecting（退避重連）
       │成功（失敗計數歸零）
       ▼
  decode() → Reading   ──decode失敗──► log + 跳過本回合
       │
       ▼  emit `reading`（前端即時顯示）
  upload_reading()
       ├ 成功 → uploaded+1；順手 drain 一筆 outbox（補傳舊資料）
       └ 失敗 → enqueue SQLite outbox + buffered+1（不中斷輪詢）
```

- **重連成功後**：恢復輪詢，並逐步補傳 outbox 積壓資料（每成功一筆上傳帶一筆，避免一次塞爆）。
- **首次上傳前**：`ensure_machine()` 用 upsert（insert on conflict do nothing）寫入本機 machine 列。
- **原則**：上傳失敗永遠不擋輪詢——讀數照收、照進 outbox，連線回來再補。

## 4. 資料模型

### Supabase（Postgres）— `supabase/schema.sql`
```sql
create table machines (
  id uuid primary key,
  name text not null,
  model text,
  modbus_address int not null default 1,
  created_at timestamptz not null default now()
);

create table readings (
  id bigint generated always as identity primary key,
  machine_id uuid not null references machines(id),
  ts timestamptz not null,                 -- 裝置採集時間 (UTC)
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

alter table machines enable row level security;
alter table readings enable row level security;
create policy ins_machines on machines for insert to anon with check (true);
create policy ins_readings on readings for insert to anon with check (true);
```

### 本地 SQLite outbox（重試佇列）
```sql
create table outbox (
  id integer primary key autoincrement,
  table_name text not null,   -- 'readings'
  payload text not null,      -- 要 POST 的 JSON
  created_at text not null
);
```
- FIFO 補傳。容量上限 `outbox_cap`（預設 100,000 筆），超過丟最舊並 log。

### 設定 `config.json`（Tauri 設定目錄）
```
serial_port, modbus_address, poll_interval_secs,
supabase_url, supabase_anon_key, machine_id(uuid), machine_name, machine_model,
outbox_cap
```
- anon key 設計上可公開，明文存放可接受，不加密。
- `machine_id` app 首次啟動產生（UUID）並保存。

## 5. 錯誤處理

| 情況 | 處理 |
|---|---|
| 序列埠開啟失敗 / USB 拔掉 | 進 Reconnecting，退避重連，emit 狀態，持續嘗試 |
| Modbus 讀取逾時 / 例外 | 單次失敗就地重試；**連續 3 次**失敗才進 Reconnecting（重開序列埠）。讀取成功後失敗計數歸零 |
| decode 長度不足 | log + 跳過本回合 |
| 上傳失敗（網路 / HTTP 非 2xx） | 進 outbox、buffered+1、**不擋輪詢** |
| outbox 滿 | 丟最舊 + log |
| Supabase 金鑰錯誤 | `test_supabase` 先驗證；持續失敗反映在狀態列 |

## 6. 最小 UI（單一視窗，React）

```
┌─────────────────────────────────────────────┐
│ ● 已連線  /dev/tty.usbserial-x  addr1  5s  [停止]│  狀態列
├─────────────────────────────────────────────┤
│ 即時讀數                                       │
│  溫度: 排氣 82°C  前軸承 65  後軸承 60          │
│  電力: 55.5kW  380V  A/B/C 123/120/121A        │
│  壓力: 供氣 7.5  系統 7.8 MPa                   │
│  狀態: 角運行   故障: 無   轉速 2950rpm         │
├─────────────────────────────────────────────┤
│ 上傳: 最後 12:00:05 ✓  已上傳 1240  待補 0      │
├─────────────────────────────────────────────┤
│ [設定 ▾] 序列埠▾ 地址 間隔 SupabaseURL key 機台名│
│          [測試上傳] [儲存]                       │
├─────────────────────────────────────────────┤
│ log: 12:00:00 已連線 …                          │
└─────────────────────────────────────────────┘
```

## 7. 測試策略（TDD）

- `protocol.rs`：單元測試 ✅（已 9 個通過）
- `buffer.rs`：`:memory:` SQLite 測 enqueue/drain 順序、容量上限
- `supabase.rs`：mock HTTP server 測 URL/headers/body 組裝與錯誤對應（不打真網路）
- `modbus.rs`：測 FC03 請求範圍與回應解析
- `pipeline.rs`（核心）：假 `RegisterReader` ＋假 `Uploader` 測狀態機——上傳失敗→進 outbox、讀取失敗→重連、補傳邏輯
- 前端：少量 vitest（數值格式化）；主要靠 `npm run tauri dev` 手動驗證

## 8. 範圍外（後續）

- 多台機台（一條匯流排多地址輪詢）— `modbus_address` 已預留
- 控制寫入（reg 9：開機/停機/加卸載）
- 告警通知、歷史趨勢圖、用電報表
- 漂亮的 UI

## 9. 待實機校正（風險）

- `docs/PROTOCOL.md` 中標 `[?]` 的換算係數（軸承溫度是否 -50 偏移、油分壓差倍率等）
- 32 位用電暫存器（reg 60/61、65/66）的單位/倍率
- USB-RS485 轉換器晶片與 macOS 驅動（CH340 / FTDI / CP210x）

# AirExpert SW — 規格書

## 1. 目標

macOS 桌面應用程式，透過 **USB ↔ RS485** 轉換器連接空壓機（Modbus RTU），
定時（可設定 5s / 10s …）採集溫度、電力消耗、運行狀態等資料，
整理後上傳到 **Supabase** 雲端資料庫。

## 2. 技術棧

| 層 | 技術 |
|---|---|
| 框架 | **Tauri v2** (Rust 後端 + Web 前端) |
| 後端 | Rust：`tokio` + `tokio-modbus` (RTU) + `tokio-serial` / `serialport`、`rusqlite`(本地暫存)、`reqwest`(Supabase REST) |
| 前端 | React + TypeScript + Vite（儀表板 / 設定） |
| 雲端 | Supabase（PostgREST + Postgres）— 使用者已有專案 |
| 本地暫存 | SQLite（離線續傳：採集先落地，再上傳，失敗重試） |

## 3. 架構

```
┌─────────── Frontend (WebView, React) ───────────┐
│  Dashboard：即時溫度/電力/壓力/狀態/故障         │
│  Settings：序列埠、輪詢間隔、Supabase 連線、機台 │
│  狀態列：連線/上傳/緩衝筆數                       │
└───────────────┬──────────────────────────────────┘
        Tauri commands / events (IPC)
┌───────────────┴──────────────────────────────────┐
│  Rust core                                         │
│  ├ serial：列舉埠、開關連線 (9600 8E1)             │
│  ├ modbus：FC03 讀 reg 0..=77                      │
│  ├ decode：register map → 結構化讀數 (見 PROTOCOL) │
│  ├ poller：tokio 定時任務，間隔可設                │
│  ├ store：SQLite 落地 + 上傳佇列                   │
│  └ uploader：批次 POST 到 Supabase，失敗重試       │
└────────────────────────────────────────────────────┘
```

## 4. 資料模型（Supabase）

### `machines`（機台主檔）
| 欄位 | 型別 | 說明 |
|---|---|---|
| id | uuid PK | |
| name | text | 顯示名稱 |
| model | text | 6080 / 6090 |
| modbus_address | int | 預設 1 |
| created_at | timestamptz | |

### `readings`（時序資料，每次輪詢一筆）
| 欄位 | 型別 | 說明 |
|---|---|---|
| id | bigint PK | |
| machine_id | uuid FK | |
| ts | timestamptz | 採集時間（裝置端 UTC） |
| discharge_temp_c | real | 排氣溫度 |
| front_bearing_c | real | 前軸承 |
| rear_bearing_c | real | 後軸承 |
| supply_pressure_mpa | real | 供氣壓力 |
| system_pressure_mpa | real | 系統壓力 |
| voltage_v | real | 電壓 |
| main_current_a/b/c | real | 主機三相電流 |
| main_power_kw | real | 主機輸出功率 |
| fan_power_kw | real | 風機輸出功率 |
| main_energy_kwh | real | 主機本次用電（reg60/61 換算） |
| fan_energy_kwh | real | 風機本次用電（reg65/66） |
| run_hours | int | 運行總時間 |
| load_hours | int | 負載總時間 |
| run_state | int | 運行狀態碼 |
| run_state_text | text | 解碼文字 |
| warning_code | int | 預警碼 |
| fault_code | int | 故障碼 |
| raw | jsonb | 原始 78 暫存器（保險，方便日後重算） |

> 設計原則：常用指標獨立成欄方便查詢/畫圖；完整原始值塞 `raw` jsonb 以防換算需修正。
> 電力消耗：除累計用電欄位外，亦可後續用 `main_power_kw` 對時間積分得 kWh。

## 5. 設定項（本地保存）

- 序列埠路徑（如 `/dev/tty.usbserial-xxxx`）
- 從站地址（預設 1）
- 輪詢間隔（秒，預設 5）
- Supabase：`url`、`anon/service key`、目標 table、machine_id
- 上傳批次大小、重試策略

## 6. MVP 範圍

1. 列舉並連接序列埠（9600 8E1），讀 reg 0..=77。
2. 解碼為結構化讀數（依 PROTOCOL.md），即時顯示於儀表板。
3. 定時採集（可設間隔）→ 落地 SQLite。
4. 批次上傳 Supabase，斷線/失敗自動重試。
5. 設定頁可填序列埠、間隔、Supabase 連線。
6. 唯讀採集（不含 reg9 控制寫入）。

## 7. 非 MVP / 後續

- 多台機器（一條匯流排多地址輪詢）— 架構已預留 `modbus_address`。
- 控制寫入（開機/停機/加卸載，reg 9）。
- 告警通知（溫度過高、故障）。
- 歷史趨勢圖、用電報表。

## 8. 風險 / 待驗證

- PROTOCOL.md 中標 `[?]` 的換算係數須以實機螢幕讀數校正。
- 32 位用電暫存器的單位/倍率未知。
- 溫度 -50 偏移是否套用到軸承溫度。
- macOS 需安裝 USB-RS485 轉換器驅動（CH340 / FTDI / CP210x）。

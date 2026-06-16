# AirExpert SW

macOS 桌面應用：透過 USB ↔ RS485 連接空壓機（Modbus RTU），定時採集溫度、電力、運行狀態等資料，整理後上傳 Supabase。

- 機型：6080 / 6090 空壓機
- 框架：Tauri v2（Rust 後端 + React/TS 前端）

## 文件

- [`docs/現場測試與上線.md`](docs/現場測試與上線.md) — 環境/build/Supabase/硬體流程 + 現場上線檢查清單
- [`docs/SPEC.md`](docs/SPEC.md) — 規格與架構
- [`docs/PROTOCOL.md`](docs/PROTOCOL.md) — RS485 Modbus 協議解碼（程式真理來源）
- `docs/6080 6090 运行参数 RS485通讯协议.xlsx` — 原始協議檔

## 開發

需求：**Node 20.19+ 或 22.12+**（Vite 7 需要）。專案附 `.nvmrc`，可 `nvm use` 切換。

```bash
nvm use                  # 切到 .nvmrc 指定的 Node（22）
npm install              # 安裝前端依賴
npm run tauri dev        # 啟動 app（開發模式）

# Rust 核心測試
cd src-tauri && cargo test --lib
# 前端格式化函式測試
npm test
```

## 打包發行（出廠預填 Supabase）

要讓用戶端零設定就能連線，於打包時用環境變數把你的 Supabase 烤進去（值不會進 repo）：

```bash
AIREXPERT_SUPABASE_URL="https://<your-ref>.supabase.co" \
AIREXPERT_SUPABASE_ANON_KEY="<your-anon-public-key>" \
npm run tauri build
```

- 未設這兩個環境變數打包 → 設定頁留空，由使用者自行輸入。
- ⚠️ repo 為 public：**切勿** commit 任何真實金鑰。用 anon（public）key，不要用 service_role。
- 上傳前須先在 Supabase SQL Editor 跑 `supabase/schema.sql` 建表。
- 若改用 GitHub Actions 自動打包，可把這兩個值設為 Actions secret，在打包步驟注入。

## 目前進度

- [x] 專案 scaffold（Tauri + React-TS）
- [x] 協議解碼模組 `src-tauri/src/protocol.rs`（含單元測試）
- [x] 序列埠列舉（`serial.rs`）
- [x] Modbus FC03 輪詢（`modbus.rs`、間隔可設）
- [x] SQLite 本地暫存 + 上傳佇列（`buffer.rs`）
- [x] Supabase 上傳（`supabase.rs`、失敗落 outbox 重試）
- [x] 背景管線狀態機（`pipeline.rs`、全自動連線/重連）
- [x] Tauri 指令接線（`lib.rs`）+ Supabase schema（`supabase/schema.sql`）
- [x] 前端儀表板 / 設定頁（`src/`：StatusBar、LiveReadings、UploadStatus、SettingsPanel、LogView）

後端管線測試：`cd src-tauri && cargo test --lib`（36 個測試）。
前端格式化函式測試：`npm test`。

## 待校正（須實機驗證）

見 [`docs/PROTOCOL.md`](docs/PROTOCOL.md) 中標 `[?]` 的換算係數，及 32 位用電暫存器的單位。

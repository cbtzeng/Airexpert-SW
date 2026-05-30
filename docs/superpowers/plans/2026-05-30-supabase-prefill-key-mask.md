# Supabase 出廠預填 + anon key 遮蔽 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 讓 app 可在「打包時」把你的 Supabase URL + anon key 烤進去（用戶端零設定即可連線），且 anon key 在設定頁畫面上以密碼欄遮蔽。

**Architecture:** 後端 `config.rs` 在載入設定時，若 `supabase_url`/`supabase_anon_key` 為空，就用「編譯期環境變數」（`option_env!`）的預設值補上——不設環境變數時行為與現在完全相同（空字串，靠 UI 輸入）。值只在打包當下從環境變數讀取，**不進 repo、不進 git**。前端設定頁把 anon key 欄改成密碼型態並加「顯示/隱藏」切換。

**Tech Stack:** Rust（`option_env!`、serde）；React + TS。

**安全前提：repo 是 public。** 任何真實金鑰只能透過打包指令的環境變數注入，或放在 gitignored 檔；**絕不可 commit**。anon key + insert-only RLS 屬低敏感，但仍不公開。

參考：`docs/superpowers/specs/2026-05-29-data-pipeline-design.md`、`docs/PROTOCOL.md`。

---

## 檔案結構

| 檔案 | 變更 |
|---|---|
| `src-tauri/src/config.rs` | `load` 改為以預設值補空欄；抽出可測的 `load_with_defaults` |
| `src/components/SettingsPanel.tsx` | anon key 改密碼欄 + 顯示/隱藏切換 |
| `README.md` | 記錄打包時注入環境變數的方式 |

---

## Task 1: config 以編譯期預設值補空欄（TDD）

**Files:**
- Modify: `src-tauri/src/config.rs`

目前 `Config::load`：
```rust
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
```

- [ ] **Step 1: 寫失敗測試**

在 `src-tauri/src/config.rs` 的 `#[cfg(test)] mod tests` 內新增三個測試：

```rust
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
        saved.serial_port = "/dev/tty.usbserial-1".into(); // 有設埠，但 supabase 為空
        saved.save(&path).unwrap();

        let c = Config::load_with_defaults(&path, "https://demo.supabase.co", "anonkey123");
        assert_eq!(c.serial_port, "/dev/tty.usbserial-1"); // 保留
        assert_eq!(c.supabase_url, "https://demo.supabase.co"); // 補上
        assert_eq!(c.supabase_anon_key, "anonkey123");
    }
```

- [ ] **Step 2: 跑測試確認失敗**

Run: `cd src-tauri && cargo test --lib config`
Expected: 編譯失敗（`load_with_defaults` 不存在）。

- [ ] **Step 3: 實作**

把 `Config::load` 替換為以下兩個方法（保留既有「檔案缺失/損毀 → 生成 machine_id」行為）：

```rust
    /// 從 JSON 檔載入；空的 Supabase 欄位以編譯期環境變數預設值補上。
    /// 未設定環境變數時預設為空字串，行為與純 UI 輸入相同。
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
```

- [ ] **Step 4: 跑測試確認通過**

Run: `cd src-tauri && cargo test --lib config`
Expected: 全部通過（原 5 個 + 新 3 個 = 8）。其中 `load_missing_file_generates_machine_id`、`save_then_load_roundtrips`、`load_corrupt_file_generates_machine_id` 仍須通過（load 仍會生成 machine_id；roundtrip 因存檔的 supabase 欄為空、預設也為空，結果不變）。

- [ ] **Step 5: 確認整體仍綠**

Run: `cd src-tauri && cargo test --lib`
Expected: 0 失敗。

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/config.rs
git commit -m "feat(config): 空的 Supabase 欄位以編譯期環境變數預設值補上"
```

---

## Task 2: 設定頁 anon key 遮蔽 + 顯示/隱藏

**Files:**
- Modify: `src/components/SettingsPanel.tsx`

目前 anon key 欄是純 text input。改成密碼型態，並加一個「顯示/隱藏」小按鈕。

- [ ] **Step 1: 在 SettingsPanel 加入本地顯示狀態**

在 `src/components/SettingsPanel.tsx` 最上方加入 `useState` 匯入與狀態。把檔案開頭：
```tsx
import type { Config, PortInfo } from "../types";
```
改為：
```tsx
import { useState } from "react";
import type { Config, PortInfo } from "../types";
```
並在 `export function SettingsPanel({...}: Props) {` 之後、`return (` 之前加入：
```tsx
  const [showKey, setShowKey] = useState(false);
```

- [ ] **Step 2: 把 anon key 欄位改成可切換的密碼欄**

找到目前的：
```tsx
        <label>Supabase anon key</label>
        <input
          type="text"
          value={config.supabase_anon_key}
          onChange={(e) => onChange({ supabase_anon_key: e.target.value })}
        />
```
替換為：
```tsx
        <label>Supabase anon key</label>
        <div className="row">
          <input
            type={showKey ? "text" : "password"}
            style={{ flex: 1 }}
            value={config.supabase_anon_key}
            onChange={(e) => onChange({ supabase_anon_key: e.target.value })}
          />
          <button type="button" onClick={() => setShowKey((v) => !v)}>
            {showKey ? "隱藏" : "顯示"}
          </button>
        </div>
```

- [ ] **Step 3: 型別檢查 + 建置**

Run: `npx tsc --noEmit`（0 錯誤）
Run: `npm run build`（成功）

- [ ] **Step 4: Commit**

```bash
git add src/components/SettingsPanel.tsx
git commit -m "feat(ui): anon key 改密碼欄並加顯示/隱藏切換"
```

---

## Task 3: 文件 — 打包時注入 Supabase 預設值

**Files:**
- Modify: `README.md`

- [ ] **Step 1: 在 README 加入「出廠預填 Supabase」一節**

在 `## 開發` 區塊之後加入：

```markdown
## 打包發行（出廠預填 Supabase）

要讓用戶端零設定就能連線，於打包時用環境變數把你的 Supabase 烤進去（值不會進 repo）：

​```bash
AIREXPERT_SUPABASE_URL="https://<your-ref>.supabase.co" \
AIREXPERT_SUPABASE_ANON_KEY="<your-anon-public-key>" \
npm run tauri build
​```

- 未設這兩個環境變數打包 → 設定頁留空，由使用者自行輸入。
- ⚠️ repo 為 public：**切勿** commit 任何真實金鑰。用 anon（public）key，不要用 service_role。
- 上傳前須先在 Supabase SQL Editor 跑 `supabase/schema.sql` 建表。
- 若改用 GitHub Actions 自動打包，可把這兩個值設為 Actions secret，在打包步驟注入。
```

> 註：上面程式區塊的反引號在實際 README 中為三個半形反引號（去掉零寬字元）。

- [ ] **Step 2: Commit**

```bash
git add README.md
git commit -m "docs: 打包時以環境變數預填 Supabase 的說明"
```

---

## 完成標準

- `cd src-tauri && cargo test --lib` 全綠（config 8 個 + 其他，共 39）。
- `npm run build` 成功；設定頁 anon key 預設遮蔽、可切換顯示。
- 不設環境變數打包 → 行為同現在（欄位空、UI 輸入）。
- 設環境變數打包 → 首次啟動設定頁已預填 Supabase URL/key（key 顯示為 ••••）。

## 範圍外

- 其他欄位（序列埠、機台名稱）仍由各機台/現場自行設定（本來就因機而異）。
- GitHub Actions 自動發行流程（未來可加）。

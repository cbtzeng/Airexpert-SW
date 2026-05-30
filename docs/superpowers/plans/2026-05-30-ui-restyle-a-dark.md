# UI 改版：風格 A（深色工業儀表板）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把陽春版前端套上 Pencil 風格 A（深色工業儀表板：大數字磚、彩色狀態膠囊、深色卡片），並用 CSS 變數做主題化，讓未來新增風格 B（淺色）只需加一組變數值 + 切換。

**Architecture:** 在 `.app` 上掛主題 class（本版固定 `theme-dark`），所有顏色走 CSS custom properties（`--bg`、`--surface`、`--text`…）。元件結構大多不變（StatusBar / LiveReadings / UploadStatus / SettingsPanel / LogView），只有 `LiveReadings` 改為「指標磚 + 狀態膠囊」版面；其餘以 CSS 重新著色。未來風格 B = 新增 `.app.theme-light { --bg: ...; }` 與切換鈕，不需改元件。

**Tech Stack:** React + TS + CSS custom properties。

參考設計：Pencil 風格 A（深色）；`docs/superpowers/specs/2026-05-29-data-pipeline-design.md` §6。
前置：本分支已先完成 `2026-05-30-supabase-prefill-key-mask.md`（SettingsPanel anon key 已是密碼欄）。

---

## 檔案結構

| 檔案 | 變更 |
|---|---|
| `src/App.css` | 整檔改寫：深色主題的 CSS 變數 + 卡片/狀態列/磚/膠囊/輸入框樣式 |
| `src/App.tsx` | `<main className="app">` → `className="app theme-dark"` |
| `src/components/LiveReadings.tsx` | 改為指標磚列 + 狀態膠囊列 |

> StatusBar / UploadStatus / LogView / SettingsPanel 不改 JSX（沿用既有 className），只靠新 CSS 著色。

---

## Task 1: 深色主題 CSS（變數化）

**Files:**
- Modify: `src/App.css`（整檔取代）

- [ ] **Step 1: 整檔取代 `src/App.css`**

```css
/* 主題變數：未來新增 .app.theme-light 即可切換風格 B */
.app.theme-dark {
  --bg: #0f172a;
  --surface: #1e293b;
  --surface-2: #0f172a;
  --logbg: #020617;
  --text: #f1f5f9;
  --muted: #94a3b8;
  --faint: #64748b;
  --border: #334155;
  --accent: #22c55e;
  --accent-ink: #052e16;
  --warn: #fbbf24;
  --danger: #ef4444;
  --pill-ok-bg: #14532d;
  --pill-ok-text: #86efac;
  --pill-bg: #334155;
  --pill-text: #cbd5e1;
}

:root {
  font-family: -apple-system, system-ui, "PingFang TC", sans-serif;
}

.app {
  background: var(--bg);
  color: var(--text);
  min-height: 100vh;
  padding: 16px 20px 28px;
  display: flex;
  flex-direction: column;
  gap: 14px;
  box-sizing: border-box;
}

/* 狀態列 */
.statusbar {
  display: flex;
  align-items: center;
  gap: 12px;
  background: var(--surface);
  border-radius: 10px;
  padding: 10px 16px;
}
.statusbar .dot { width: 11px; height: 11px; border-radius: 50%; display: inline-block; }
.statusbar strong { font-size: 16px; }
.statusbar .spacer { flex: 1; }
.muted { color: var(--muted); font-size: 0.85em; }
.error { color: #fca5a5; }

/* 卡片 */
.card {
  background: var(--surface);
  border-radius: 12px;
  padding: 16px 18px;
}
.card h3 { margin: 0 0 12px; font-size: 15px; }
.card-head { display: flex; align-items: center; margin-bottom: 12px; }
.card-head h3 { margin: 0; }
.card-head .spacer { flex: 1; }

/* 指標磚 */
.tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 12px; }
.tile { background: var(--surface-2); border-radius: 10px; padding: 14px; display: flex; flex-direction: column; gap: 6px; }
.tile-value { font-size: 28px; font-weight: 700; font-variant-numeric: tabular-nums; }
.tile-value.warn { color: var(--warn); }
.tile-label { font-size: 12px; color: var(--muted); }

/* 狀態膠囊 */
.pills { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 14px; }
.pill { padding: 6px 12px; border-radius: 999px; font-size: 12px; background: var(--pill-bg); color: var(--pill-text); }
.pill.ok { background: var(--pill-ok-bg); color: var(--pill-ok-text); font-weight: 600; }

/* 上傳狀態 */
.upload-row { display: flex; gap: 20px; flex-wrap: wrap; font-size: 13px; }
.upload-ok { color: var(--pill-ok-text); }

/* 設定表單 */
.form-grid { display: grid; grid-template-columns: 130px 1fr; gap: 10px 12px; align-items: center; margin-bottom: 12px; }
.form-grid > label { color: var(--muted); font-size: 13px; }
.form-grid input, .form-grid select {
  padding: 8px 12px; border: 1px solid var(--border); border-radius: 8px;
  background: var(--surface-2); color: var(--text); font-size: 13px; width: 100%; box-sizing: border-box;
}
.row { display: flex; gap: 8px; align-items: center; }
button {
  padding: 8px 16px; border: 1px solid var(--border); border-radius: 8px;
  background: var(--surface-2); color: var(--text); cursor: pointer; font-size: 13px;
}
button:hover { border-color: var(--muted); }
button.primary { background: var(--accent); color: var(--accent-ink); border-color: var(--accent); font-weight: 600; }
button.danger { background: var(--danger); color: #fff; border-color: var(--danger); }

/* log */
.log { background: var(--logbg); color: var(--faint); padding: 10px 12px; border-radius: 10px; max-height: 150px; overflow: auto; font-size: 11px; white-space: pre-wrap; line-height: 1.6; }
```

- [ ] **Step 2: Commit**（其餘元件下個 task 才配合，先存樣式）

```bash
git add src/App.css
git commit -m "feat(ui): 深色主題 A 的 CSS 變數與樣式"
```

---

## Task 2: LiveReadings 改為指標磚 + 狀態膠囊

**Files:**
- Modify: `src/components/LiveReadings.tsx`（整檔取代）

- [ ] **Step 1: 整檔取代 `src/components/LiveReadings.tsx`**

```tsx
import type { Reading } from "../types";
import { fmt, fmtInt } from "../format";

function Tile({ value, label, warn }: { value: string; label: string; warn?: boolean }) {
  return (
    <div className="tile">
      <span className={warn ? "tile-value warn" : "tile-value"}>{value}</span>
      <span className="tile-label">{label}</span>
    </div>
  );
}

export function LiveReadings({ reading }: { reading: Reading | null }) {
  const r = reading;
  return (
    <div className="card">
      <div className="card-head">
        <h3>即時讀數</h3>
        <span className="spacer" />
        {r && <span className="muted">運行 {fmtInt(r.run_hours)} h</span>}
      </div>
      {!r ? (
        <p className="muted">尚無資料</p>
      ) : (
        <>
          <div className="tiles">
            <Tile value={`${fmt(r.discharge_temp_c)}°C`} label="排氣溫度" warn={r.discharge_temp_c >= 100} />
            <Tile value={fmt(r.main_power_kw)} label="主機功率 kW" />
            <Tile value={fmt(r.system_pressure_mpa, 2)} label="系統壓力 MPa" />
            <Tile value={fmt(r.voltage_v, 0)} label="電壓 V" />
          </div>
          <div className="pills">
            <span className="pill ok">運行：{r.run_state_text}</span>
            <span className="pill">故障：{r.fault_code ? `${r.fault_text} (${r.fault_code})` : "無"}</span>
            <span className="pill">預警：{r.warning_code ? `${r.warning_text} (${r.warning_code})` : "無"}</span>
            <span className="pill">轉速 {fmtInt(r.main_rpm)} / {fmtInt(r.fan_rpm)} rpm</span>
          </div>
        </>
      )}
    </div>
  );
}
```

- [ ] **Step 2: 型別檢查 + 建置**

Run: `npx tsc --noEmit`（0 錯誤）
Run: `npm run build`（成功）

- [ ] **Step 3: Commit**

```bash
git add src/components/LiveReadings.tsx
git commit -m "feat(ui): LiveReadings 改為指標磚 + 狀態膠囊"
```

---

## Task 3: 套用主題 class、按鈕語意、上傳/log 樣式對齊

**Files:**
- Modify: `src/App.tsx`
- Modify: `src/components/StatusBar.tsx`
- Modify: `src/components/UploadStatus.tsx`
- Modify: `src/components/SettingsPanel.tsx`

- [ ] **Step 1: App.tsx 掛主題 class**

在 `src/App.tsx`，把 `<main className="app">` 改為：
```tsx
    <main className="app theme-dark">
```

- [ ] **Step 2: StatusBar 停止鈕用 danger 樣式**

在 `src/components/StatusBar.tsx`，把停止按鈕：
```tsx
        <button onClick={onStop}>停止</button>
```
改為：
```tsx
        <button className="danger" onClick={onStop}>停止</button>
```

- [ ] **Step 3: UploadStatus 用 card-head 與綠色勾選**

在 `src/components/UploadStatus.tsx`，整檔取代為：
```tsx
import type { StatusSnapshot } from "../types";
import { fmtTime } from "../format";

export function UploadStatus({ status }: { status: StatusSnapshot }) {
  return (
    <div className="card">
      <h3>上傳狀態</h3>
      <div className="upload-row">
        <span className="upload-ok">最後上傳：{fmtTime(status.last_upload_iso)}{status.last_upload_iso ? " ✓" : ""}</span>
        <span>已上傳：{status.uploaded_count}</span>
        <span>待補：{status.buffered_count}</span>
      </div>
      {status.last_error && <p className="error">⚠ {status.last_error}</p>}
    </div>
  );
}
```

- [ ] **Step 4: SettingsPanel 儲存鈕用 primary 樣式**

在 `src/components/SettingsPanel.tsx`，把「儲存並套用」按鈕：
```tsx
        <button type="button" onClick={onSave}>儲存並套用</button>
```
改為：
```tsx
        <button type="button" className="primary" onClick={onSave}>儲存並套用</button>
```

- [ ] **Step 5: 建置確認**

Run: `npx tsc --noEmit`（0 錯誤）
Run: `npm run build`（成功）

- [ ] **Step 6: Commit**

```bash
git add src/App.tsx src/components/StatusBar.tsx src/components/UploadStatus.tsx src/components/SettingsPanel.tsx
git commit -m "feat(ui): 套用深色主題 class 與按鈕語意樣式"
```

---

## Task 4: 視覺驗證

**Files:** （無，僅驗證）

- [ ] **Step 1: 啟動並截圖**

需 Node 22（`nvm use`）。Run: `npm run tauri dev`（背景啟動）。等視窗出現後人工確認：深色背景、大數字磚、彩色狀態膠囊、設定頁深色輸入框（anon key 為密碼欄）、log 深色。與 Pencil 風格 A 對齊。
- 無硬體時即時讀數顯示「尚無資料」、狀態列顯示重連中皆屬正常。

- [ ] **Step 2: 結束 dev、回報**

確認無誤後關閉視窗。

## 完成標準

- `npm run build` 成功、`npm test` 仍綠、`cargo test --lib` 仍綠。
- `tauri dev` 視窗呈現深色風格 A，與 Pencil mockup 一致。
- 主題以 CSS 變數驅動；未來加 `.app.theme-light` + 切換即得風格 B。

## 範圍外（本版不做）

- 風格 B（淺色）的實際變數值與切換 UI（已預留架構）。
- 圖表、報表、告警。

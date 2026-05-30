import { useState } from "react";
import type { Config, PortInfo } from "../types";

interface Props {
  config: Config;
  ports: PortInfo[];
  onChange: (patch: Partial<Config>) => void;
  onSave: () => void;
  onTest: () => void;
  onRefreshPorts: () => void;
  testResult: string | null;
}

export function SettingsPanel({
  config, ports, onChange, onSave, onTest, onRefreshPorts, testResult,
}: Props) {
  const [showKey, setShowKey] = useState(false);
  return (
    <div className="card">
      <h3>設定</h3>
      <div className="form-grid">
        <label>序列埠</label>
        <div className="row">
          <select
            value={config.serial_port}
            onChange={(e) => onChange({ serial_port: e.target.value })}
          >
            <option value="">— 請選擇 —</option>
            {ports.map((p) => (
              <option key={p.path} value={p.path}>
                {p.path} ({p.kind})
              </option>
            ))}
          </select>
          <button type="button" onClick={onRefreshPorts}>重新整理</button>
        </div>

        <label>從站地址</label>
        <input
          type="number"
          value={config.modbus_address}
          onChange={(e) => onChange({ modbus_address: Number(e.target.value) })}
        />

        <label>輪詢間隔 (秒)</label>
        <input
          type="number"
          min={1}
          value={config.poll_interval_secs}
          onChange={(e) => onChange({ poll_interval_secs: Number(e.target.value) })}
        />

        <label>Supabase URL</label>
        <input
          type="text"
          value={config.supabase_url}
          placeholder="https://xxxx.supabase.co"
          onChange={(e) => onChange({ supabase_url: e.target.value })}
        />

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

        <label>機台名稱</label>
        <input
          type="text"
          value={config.machine_name}
          onChange={(e) => onChange({ machine_name: e.target.value })}
        />

        <label>機型</label>
        <input
          type="text"
          value={config.machine_model}
          placeholder="6080 / 6090"
          onChange={(e) => onChange({ machine_model: e.target.value })}
        />
      </div>

      <div className="row">
        <button type="button" onClick={onTest}>測試上傳</button>
        <button type="button" className="primary" onClick={onSave}>儲存並套用</button>
        {testResult && <span className="muted">{testResult}</span>}
      </div>
    </div>
  );
}

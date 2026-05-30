import { useEffect, useState } from "react";
import { api, onLog, onReading, onStatus } from "./api";
import type { Config, PortInfo, Reading, StatusSnapshot } from "./types";
import { StatusBar } from "./components/StatusBar";
import { LiveReadings } from "./components/LiveReadings";
import { UploadStatus } from "./components/UploadStatus";
import { LogView } from "./components/LogView";
import { SettingsPanel } from "./components/SettingsPanel";
import "./App.css";

const EMPTY_STATUS: StatusSnapshot = {
  conn: null,
  latest: null,
  uploaded_count: 0,
  buffered_count: 0,
  last_upload_iso: null,
  last_error: null,
};

function App() {
  const [status, setStatus] = useState<StatusSnapshot>(EMPTY_STATUS);
  const [reading, setReading] = useState<Reading | null>(null);
  const [config, setConfig] = useState<Config | null>(null);
  const [ports, setPorts] = useState<PortInfo[]>([]);
  const [logs, setLogs] = useState<string[]>([]);
  const [testResult, setTestResult] = useState<string | null>(null);

  useEffect(() => {
    api.getConfig().then(setConfig).catch(() => {});
    api.getStatus().then(setStatus).catch(() => {});
    api.listSerialPorts().then(setPorts).catch(() => {});

    let cancelled = false;
    const unsubs: Array<() => void> = [];
    Promise.all([
      onStatus((s) => setStatus(s)),
      onReading((r) => setReading(r)),
      onLog((line) =>
        setLogs((prev) =>
          [`${new Date().toLocaleTimeString()} ${line}`, ...prev].slice(0, 50),
        ),
      ),
    ]).then((fns) => {
      if (cancelled) {
        fns.forEach((u) => u());
      } else {
        unsubs.push(...fns);
      }
    });

    return () => {
      cancelled = true;
      unsubs.forEach((u) => u());
    };
  }, []);

  const updateConfig = (patch: Partial<Config>) =>
    setConfig((c) => (c ? { ...c, ...patch } : c));

  const save = async () => {
    if (!config) return;
    // 只持久化設定。不做 stop→start：stop 非同步，緊接 start 會與仍在睡的舊執行緒競態而雙開。
    // 首次設定完成可按「開始」啟動；若管線已在執行，重啟 App 套用新設定。
    try {
      await api.setConfig(config);
      setTestResult("已儲存。尚未啟動可按「開始」；若已在執行，重啟 App 套用新設定。");
    } catch (e) {
      setTestResult(`儲存失敗：${String(e)}`);
    }
  };

  const test = async () => {
    if (!config) return;
    setTestResult("測試中…");
    try {
      await api.testSupabase(config.supabase_url, config.supabase_anon_key);
      setTestResult("✓ Supabase 連線成功");
    } catch (e) {
      setTestResult(`✗ ${String(e)}`);
    }
  };

  const refreshPorts = () => api.listSerialPorts().then(setPorts).catch(() => {});

  return (
    <main className="app theme-dark">
      <StatusBar
        conn={status.conn}
        port={config?.serial_port ?? ""}
        intervalSecs={config?.poll_interval_secs ?? 0}
        onStart={() => api.startPipeline().catch((e) => setTestResult(String(e)))}
        onStop={() => api.stopPipeline().catch((e) => setTestResult(String(e)))}
      />
      <LiveReadings reading={reading ?? status.latest} />
      <UploadStatus status={status} />
      {config && (
        <SettingsPanel
          config={config}
          ports={ports}
          onChange={updateConfig}
          onSave={save}
          onTest={test}
          onRefreshPorts={refreshPorts}
          testResult={testResult}
        />
      )}
      <LogView lines={logs} />
    </main>
  );
}

export default App;

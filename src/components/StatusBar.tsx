import type { ConnState } from "../types";
import { connColor, connLabel } from "../format";

interface Props {
  conn: ConnState | null;
  port: string;
  intervalSecs: number;
  onStart: () => void;
  onStop: () => void;
}

export function StatusBar({ conn, port, intervalSecs, onStart, onStop }: Props) {
  const active = conn === "polling" || conn === "connecting" || conn === "reconnecting";
  return (
    <div className="statusbar">
      <span className="dot" style={{ backgroundColor: connColor(conn) }} />
      <strong>{connLabel(conn)}</strong>
      <span className="muted">{port || "未設定序列埠"}</span>
      <span className="muted">{intervalSecs}s</span>
      <span className="spacer" />
      {active ? (
        <button className="danger" onClick={onStop}>停止</button>
      ) : (
        <button onClick={onStart}>開始</button>
      )}
    </div>
  );
}

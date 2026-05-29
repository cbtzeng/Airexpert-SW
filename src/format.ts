import type { ConnState } from "./types";

export function connLabel(conn: ConnState | null): string {
  switch (conn) {
    case "polling": return "輪詢中";
    case "connecting": return "連線中";
    case "reconnecting": return "重連中";
    case "disconnected": return "已停止";
    default: return "未連線";
  }
}

export function connColor(conn: ConnState | null): string {
  switch (conn) {
    case "polling": return "#22c55e";
    case "connecting":
    case "reconnecting": return "#f59e0b";
    default: return "#9ca3af";
  }
}

/** 數值格式化；null/undefined/NaN 顯示 "—"。 */
export function fmt(n: number | null | undefined, digits = 1): string {
  if (n === null || n === undefined || Number.isNaN(n)) return "—";
  return n.toFixed(digits);
}

export function fmtInt(n: number | null | undefined): string {
  if (n === null || n === undefined || Number.isNaN(n)) return "—";
  return Math.round(n).toString();
}

/** 本地時間 HH:MM:SS（給 ISO 字串）。 */
export function fmtTime(iso: string | null): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "—";
  return d.toLocaleTimeString();
}

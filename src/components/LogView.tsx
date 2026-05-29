export function LogView({ lines }: { lines: string[] }) {
  return (
    <div className="card">
      <h3>事件紀錄</h3>
      <pre className="log">{lines.length ? lines.join("\n") : "—"}</pre>
    </div>
  );
}

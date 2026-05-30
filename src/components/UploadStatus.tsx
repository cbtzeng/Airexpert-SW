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

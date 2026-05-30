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

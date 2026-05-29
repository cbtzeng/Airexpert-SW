import type { Reading } from "../types";
import { fmt, fmtInt } from "../format";

function Item({ label, value }: { label: string; value: string }) {
  return (
    <div className="reading-item">
      <span className="reading-label">{label}</span>
      <span className="reading-value">{value}</span>
    </div>
  );
}

export function LiveReadings({ reading }: { reading: Reading | null }) {
  const r = reading;
  return (
    <div className="card">
      <h3>即時讀數</h3>
      {!r ? (
        <p className="muted">尚無資料</p>
      ) : (
        <div className="reading-groups">
          <section>
            <h4>溫度 (°C)</h4>
            <Item label="排氣" value={fmt(r.discharge_temp_c)} />
            <Item label="前軸承" value={fmt(r.front_bearing_c)} />
            <Item label="後軸承" value={fmt(r.rear_bearing_c)} />
          </section>
          <section>
            <h4>電力</h4>
            <Item label="主機功率 kW" value={fmt(r.main_power_kw)} />
            <Item label="風機功率 kW" value={fmt(r.fan_power_kw)} />
            <Item label="電壓 V" value={fmt(r.voltage_v, 0)} />
            <Item label="主機電流 A/B/C" value={`${fmt(r.main_current_a)} / ${fmt(r.main_current_b)} / ${fmt(r.main_current_c)}`} />
          </section>
          <section>
            <h4>壓力 (MPa)</h4>
            <Item label="供氣" value={fmt(r.supply_pressure_mpa, 2)} />
            <Item label="系統" value={fmt(r.system_pressure_mpa, 2)} />
          </section>
          <section>
            <h4>狀態</h4>
            <Item label="運行" value={`${r.run_state_text} (${r.run_state})`} />
            <Item label="故障" value={r.fault_code ? `${r.fault_text} (${r.fault_code})` : "無"} />
            <Item label="預警" value={r.warning_code ? `${r.warning_text} (${r.warning_code})` : "無"} />
            <Item label="主機/風機轉速" value={`${fmtInt(r.main_rpm)} / ${fmtInt(r.fan_rpm)}`} />
          </section>
        </div>
      )}
    </div>
  );
}

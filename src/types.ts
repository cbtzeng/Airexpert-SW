// 對應 src-tauri 的 serde 結構（欄位 snake_case）。

export type ConnState = "disconnected" | "connecting" | "polling" | "reconnecting";

export interface Reading {
  discharge_temp_c: number;
  front_bearing_c: number;
  rear_bearing_c: number;
  supply_pressure_mpa: number;
  system_pressure_mpa: number;
  oil_diff_pressure_mpa: number;
  voltage_v: number;
  main_current_a: number;
  main_current_b: number;
  main_current_c: number;
  fan_current_a: number;
  fan_current_b: number;
  fan_current_c: number;
  main_out_voltage_v: number;
  main_out_current_a: number;
  main_out_freq_hz: number;
  main_power_kw: number;
  fan_out_voltage_v: number;
  fan_out_current_a: number;
  fan_out_freq_hz: number;
  fan_power_kw: number;
  main_energy_raw: number;
  fan_energy_raw: number;
  run_hours: number;
  load_hours: number;
  timer_s: number;
  main_rpm: number;
  fan_rpm: number;
  run_state: number;
  run_state_text: string;
  warning_code: number;
  warning_text: string;
  fault_code: number;
  fault_text: string;
  fault_value: number;
  raw: number[];
}

export interface StatusSnapshot {
  conn: ConnState | null;
  latest: Reading | null;
  uploaded_count: number;
  buffered_count: number;
  last_upload_iso: string | null;
  last_error: string | null;
}

export interface Config {
  serial_port: string;
  modbus_address: number;
  poll_interval_secs: number;
  supabase_url: string;
  supabase_anon_key: string;
  machine_id: string;
  machine_name: string;
  machine_model: string;
  outbox_cap: number;
}

export interface PortInfo {
  path: string;
  kind: string;
}

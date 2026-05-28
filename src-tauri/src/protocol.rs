//! 6080 / 6090 空壓機 Modbus 暫存器解碼。
//!
//! 真理來源：`docs/PROTOCOL.md`。本檔的暫存器偏移、換算與代碼表必須與該文件一致。
//! 標記 `[?]` 的換算為推定，須以實機螢幕讀數校正。

use serde::{Deserialize, Serialize};

/// 一次輪詢要讀取的暫存器數量（偏移 0..=77，共 78 個）。
pub const REGISTER_COUNT: u16 = 78;
/// 讀取起始偏移。
pub const REGISTER_START: u16 = 0;

/// 暫存器偏移（10 進制），對應 `docs/PROTOCOL.md` §3。
pub mod reg {
    pub const SUPPLY_PRESSURE: usize = 0;
    pub const DISCHARGE_TEMP: usize = 1;
    pub const RUN_HOURS: usize = 2;
    pub const LOAD_HOURS: usize = 3;
    pub const MAIN_CURRENT_A: usize = 4;
    pub const MAIN_CURRENT_B: usize = 5;
    pub const MAIN_CURRENT_C: usize = 6;
    pub const SYSTEM_PRESSURE: usize = 15;
    pub const FRONT_BEARING_TEMP: usize = 16;
    pub const FAN_CURRENT_A: usize = 17;
    pub const FAN_CURRENT_B: usize = 18;
    pub const FAN_CURRENT_C: usize = 19;
    pub const VOLTAGE: usize = 24;
    pub const WARNING: usize = 25;
    pub const RUN_STATE: usize = 26;
    pub const TIMER_S: usize = 27;
    pub const FAULT: usize = 28;
    pub const FAULT_VALUE: usize = 29;
    pub const MAIN_OUT_VOLTAGE: usize = 32;
    pub const MAIN_OUT_CURRENT: usize = 33;
    pub const MAIN_OUT_FREQ: usize = 34;
    pub const MAIN_POWER_KW: usize = 35;
    pub const FAN_OUT_VOLTAGE: usize = 36;
    pub const FAN_OUT_CURRENT: usize = 37;
    pub const FAN_OUT_FREQ: usize = 38;
    pub const FAN_POWER_KW: usize = 39;
    pub const MAIN_RPM: usize = 40;
    pub const FAN_RPM: usize = 41;
    pub const MAIN_ENERGY_HI: usize = 60;
    pub const MAIN_ENERGY_LO: usize = 61;
    pub const REAR_BEARING_TEMP: usize = 62;
    pub const OIL_DIFF_PRESSURE: usize = 63;
    pub const FAN_ENERGY_HI: usize = 65;
    pub const FAN_ENERGY_LO: usize = 66;
}

/// 解碼後的結構化讀數。對應 `docs/SPEC.md` §4 `readings` 表。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    // 溫度 (°C)
    pub discharge_temp_c: f32,
    pub front_bearing_c: f32,
    pub rear_bearing_c: f32,
    // 壓力 (MPa)
    pub supply_pressure_mpa: f32,
    pub system_pressure_mpa: f32,
    pub oil_diff_pressure_mpa: f32,
    // 電力
    pub voltage_v: f32,
    pub main_current_a: f32,
    pub main_current_b: f32,
    pub main_current_c: f32,
    pub fan_current_a: f32,
    pub fan_current_b: f32,
    pub fan_current_c: f32,
    pub main_out_voltage_v: f32,
    pub main_out_current_a: f32,
    pub main_out_freq_hz: f32,
    pub main_power_kw: f32,
    pub fan_out_voltage_v: f32,
    pub fan_out_current_a: f32,
    pub fan_out_freq_hz: f32,
    pub fan_power_kw: f32,
    /// 主機本次用電原始 32 位值（單位/倍率未定，見 PROTOCOL `[?]`）。
    pub main_energy_raw: u32,
    /// 風機本次用電原始 32 位值。
    pub fan_energy_raw: u32,
    // 基本
    pub run_hours: u16,
    pub load_hours: u16,
    pub timer_s: u16,
    pub main_rpm: u16,
    pub fan_rpm: u16,
    // 狀態 / 代碼
    pub run_state: u16,
    pub run_state_text: String,
    pub warning_code: u16,
    pub warning_text: String,
    pub fault_code: u16,
    pub fault_text: String,
    pub fault_value: u16,
    /// 完整原始暫存器，方便日後重算（對應 SPEC `raw` jsonb）。
    pub raw: Vec<u16>,
}

#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("暫存器數量不足：需要 {need} 個，實得 {got} 個")]
    TooShort { need: usize, got: usize },
}

/// 把一個暫存器值除以倍率（÷10、÷100…）。
#[inline]
fn scaled(regs: &[u16], offset: usize, divisor: f32) -> f32 {
    regs[offset] as f32 / divisor
}

/// 組合 32 位值：(高字 << 16) | 低字。
#[inline]
fn u32_from(regs: &[u16], hi: usize, lo: usize) -> u32 {
    ((regs[hi] as u32) << 16) | (regs[lo] as u32)
}

/// 把整批暫存器（偏移 0 起算）解碼為 [`Reading`]。
pub fn decode(regs: &[u16]) -> Result<Reading, DecodeError> {
    let need = reg::FAN_ENERGY_LO + 1;
    if regs.len() < need {
        return Err(DecodeError::TooShort {
            need,
            got: regs.len(),
        });
    }

    let run_state = regs[reg::RUN_STATE];
    let warning_code = regs[reg::WARNING];
    let fault_code = regs[reg::FAULT];

    Ok(Reading {
        // 排氣溫度有 -50 偏移（相容 pltmb2）；軸承溫度暫定 ×1 [?]
        discharge_temp_c: regs[reg::DISCHARGE_TEMP] as i32 as f32 - 50.0,
        front_bearing_c: regs[reg::FRONT_BEARING_TEMP] as f32,
        rear_bearing_c: regs[reg::REAR_BEARING_TEMP] as f32,

        supply_pressure_mpa: scaled(regs, reg::SUPPLY_PRESSURE, 100.0),
        system_pressure_mpa: scaled(regs, reg::SYSTEM_PRESSURE, 100.0),
        oil_diff_pressure_mpa: scaled(regs, reg::OIL_DIFF_PRESSURE, 100.0),

        voltage_v: regs[reg::VOLTAGE] as f32,
        main_current_a: scaled(regs, reg::MAIN_CURRENT_A, 10.0),
        main_current_b: scaled(regs, reg::MAIN_CURRENT_B, 10.0),
        main_current_c: scaled(regs, reg::MAIN_CURRENT_C, 10.0),
        fan_current_a: scaled(regs, reg::FAN_CURRENT_A, 10.0),
        fan_current_b: scaled(regs, reg::FAN_CURRENT_B, 10.0),
        fan_current_c: scaled(regs, reg::FAN_CURRENT_C, 10.0),
        main_out_voltage_v: scaled(regs, reg::MAIN_OUT_VOLTAGE, 10.0),
        main_out_current_a: scaled(regs, reg::MAIN_OUT_CURRENT, 10.0),
        main_out_freq_hz: scaled(regs, reg::MAIN_OUT_FREQ, 10.0),
        main_power_kw: scaled(regs, reg::MAIN_POWER_KW, 10.0),
        fan_out_voltage_v: scaled(regs, reg::FAN_OUT_VOLTAGE, 10.0),
        fan_out_current_a: scaled(regs, reg::FAN_OUT_CURRENT, 10.0),
        fan_out_freq_hz: scaled(regs, reg::FAN_OUT_FREQ, 10.0),
        fan_power_kw: scaled(regs, reg::FAN_POWER_KW, 10.0),
        main_energy_raw: u32_from(regs, reg::MAIN_ENERGY_HI, reg::MAIN_ENERGY_LO),
        fan_energy_raw: u32_from(regs, reg::FAN_ENERGY_HI, reg::FAN_ENERGY_LO),

        run_hours: regs[reg::RUN_HOURS],
        load_hours: regs[reg::LOAD_HOURS],
        timer_s: regs[reg::TIMER_S],
        main_rpm: regs[reg::MAIN_RPM],
        fan_rpm: regs[reg::FAN_RPM],

        run_state,
        run_state_text: run_state_text(run_state).to_string(),
        warning_code,
        warning_text: warning_text(warning_code).to_string(),
        fault_code,
        fault_text: fault_text(fault_code).to_string(),
        fault_value: regs[reg::FAULT_VALUE],

        raw: regs.to_vec(),
    })
}

/// 運行狀態碼 → 文字（PROTOCOL §4.1）。
pub fn run_state_text(code: u16) -> &'static str {
    match code {
        0 => "—",
        1 => "故障停機",
        2 => "急停",
        3 => "停機延時",
        4 => "變頻啟動",
        5 => "星啟動",
        6 => "角運行",
        7 => "自動卸載運行",
        8 => "自動加載運行",
        9 => "空車過久停機",
        10 => "設備已停止",
        11 => "軟啟動",
        12 => "預開主機變頻器",
        16 => "準備啟動",
        17 => "手動卸載運行",
        18 => "手動加載運行",
        19 => "主機變頻器收到運行指令",
        21 => "風機變頻器收到運行指令",
        22 => "變頻運行",
        23 => "溫度過低",
        24 => "斷電待啟準備",
        25 => "系統洩放中",
        _ => "未知狀態",
    }
}

/// 預警碼 → 文字（PROTOCOL §4.2）。
pub fn warning_text(code: u16) -> &'static str {
    match code {
        0 => "無",
        1 => "排氣溫度高預警",
        2 => "系統溫度高",
        3 => "溫度3高",
        8 => "油濾器使用時間到",
        9 => "油分器使用時間到",
        10 => "空濾器使用時間到",
        11 => "潤滑油使用時間到",
        12 => "潤滑脂使用時間到",
        13 => "油濾器堵塞",
        14 => "油分器堵塞",
        15 => "空濾器堵塞",
        16 => "主機變頻器收到停機指令",
        17 => "風機變頻器收到停機指令",
        18 => "壓差預警",
        _ => "未知預警",
    }
}

/// 故障碼 → 文字（PROTOCOL §4.3）。
pub fn fault_text(code: u16) -> &'static str {
    match code {
        0 => "無",
        1 => "主機過載",
        2 => "主機不平衡",
        3 => "主機缺相",
        4 => "風機過載",
        6 => "溫度1傳感器失靈",
        7 => "溫度1高",
        10 => "壓力1傳感器失靈",
        11 => "壓力1高",
        12 => "壓力2傳感器失靈",
        13 => "壓力2高",
        14 => "壓差高停機",
        16 => "使用錯誤",
        17 => "預警過久停機",
        18 => "電壓過低",
        19 => "電壓過高",
        20 => "相序錯誤（錯相）",
        21 => "相序錯誤（缺相）",
        22 => "缺水",
        23 => "油氣桶溫度高",
        24 => "線圈溫度高",
        25 => "線圈溫度高",
        26 => "電氣故障",
        27 => "主機過載",
        28 => "風機過載",
        29 => "空氣端故障",
        30 => "冷乾機故障",
        31 => "主機變頻器故障 I/O",
        32 => "風機變頻器故障 I/O",
        33 => "讀主機變頻器故障",
        34 => "關主機變頻器故障",
        35 => "主機變頻器故障（通訊讀取）",
        36 => "讀風機變頻器故障",
        37 => "軟啟動器故障",
        38 => "風機變頻器故障（通訊讀取）",
        39 => "溫度2傳感器失靈",
        40 => "溫度2高",
        41 => "溫度3傳感器失靈",
        42 => "溫度3高",
        _ => "未知故障",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 建一個全 0 的 78 暫存器陣列，方便逐項設定後測試。
    fn blank() -> Vec<u16> {
        vec![0u16; REGISTER_COUNT as usize]
    }

    #[test]
    fn decode_rejects_short_input() {
        let regs = vec![0u16; 10];
        assert!(matches!(decode(&regs), Err(DecodeError::TooShort { .. })));
    }

    #[test]
    fn pressure_scales_by_100() {
        let mut regs = blank();
        regs[reg::SUPPLY_PRESSURE] = 750; // 7.50 MPa
        regs[reg::SYSTEM_PRESSURE] = 812; // 8.12 MPa
        let r = decode(&regs).unwrap();
        assert_eq!(r.supply_pressure_mpa, 7.50);
        assert_eq!(r.system_pressure_mpa, 8.12);
    }

    #[test]
    fn current_and_power_scale_by_10() {
        let mut regs = blank();
        regs[reg::MAIN_CURRENT_A] = 1234; // 123.4 A
        regs[reg::MAIN_POWER_KW] = 555; // 55.5 kW
        let r = decode(&regs).unwrap();
        assert_eq!(r.main_current_a, 123.4);
        assert_eq!(r.main_power_kw, 55.5);
    }

    #[test]
    fn discharge_temp_has_minus_50_offset() {
        let mut regs = blank();
        regs[reg::DISCHARGE_TEMP] = 130; // 130 - 50 = 80°C
        let r = decode(&regs).unwrap();
        assert_eq!(r.discharge_temp_c, 80.0);

        // 可表示負溫
        regs[reg::DISCHARGE_TEMP] = 30; // 30 - 50 = -20°C
        let r = decode(&regs).unwrap();
        assert_eq!(r.discharge_temp_c, -20.0);
    }

    #[test]
    fn energy_combines_two_registers_as_u32() {
        let mut regs = blank();
        regs[reg::MAIN_ENERGY_HI] = 0x0001;
        regs[reg::MAIN_ENERGY_LO] = 0x86A0; // 0x000186A0 = 100000
        let r = decode(&regs).unwrap();
        assert_eq!(r.main_energy_raw, 100_000);
    }

    #[test]
    fn integer_fields_pass_through() {
        let mut regs = blank();
        regs[reg::RUN_HOURS] = 12345;
        regs[reg::VOLTAGE] = 380;
        regs[reg::MAIN_RPM] = 2950;
        let r = decode(&regs).unwrap();
        assert_eq!(r.run_hours, 12345);
        assert_eq!(r.voltage_v, 380.0);
        assert_eq!(r.main_rpm, 2950);
    }

    #[test]
    fn codes_decode_to_text() {
        let mut regs = blank();
        regs[reg::RUN_STATE] = 6;
        regs[reg::WARNING] = 1;
        regs[reg::FAULT] = 22;
        let r = decode(&regs).unwrap();
        assert_eq!(r.run_state_text, "角運行");
        assert_eq!(r.warning_text, "排氣溫度高預警");
        assert_eq!(r.fault_text, "缺水");
    }

    #[test]
    fn unknown_codes_are_labelled() {
        assert_eq!(run_state_text(999), "未知狀態");
        assert_eq!(warning_text(999), "未知預警");
        assert_eq!(fault_text(999), "未知故障");
        assert_eq!(fault_text(0), "無");
    }

    #[test]
    fn raw_is_preserved() {
        let regs = blank();
        let r = decode(&regs).unwrap();
        assert_eq!(r.raw.len(), REGISTER_COUNT as usize);
    }
}

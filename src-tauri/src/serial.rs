//! 序列埠列舉（USB-RS485 轉換器）。

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct PortInfo {
    pub path: String,
    /// 類型描述，如 "USB", "Bluetooth"，方便使用者辨識。
    pub kind: String,
}

/// 列出系統可用序列埠。
pub fn list_ports() -> Vec<PortInfo> {
    match tokio_serial::available_ports() {
        Ok(ports) => ports
            .into_iter()
            .map(|p| PortInfo {
                path: p.port_name,
                kind: format!("{:?}", p.port_type),
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_ports_does_not_panic() {
        // 不同機器埠數不定；只驗證能呼叫且回傳 Vec。
        let _ = list_ports();
    }
}

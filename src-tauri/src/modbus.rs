//! Modbus RTU 讀取。FC03 讀保持暫存器 0..=77。

use crate::protocol::{REGISTER_COUNT, REGISTER_START};

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("連線失敗: {0}")]
    Connect(String),
    #[error("讀取失敗: {0}")]
    Read(String),
}

/// 讀取一整批暫存器的介面。pipeline 依賴此 trait。
#[async_trait::async_trait]
pub trait RegisterReader: Send {
    /// 讀回 REGISTER_COUNT 個暫存器（從 REGISTER_START 起）。
    async fn read_all(&mut self) -> Result<Vec<u16>, ReadError>;
}

use tokio_modbus::prelude::*;
use tokio_serial::SerialStream;

/// 真實 RTU 讀取器：每次 read_all 開啟序列埠、讀取、關閉。
/// 簡單可靠（每回合短連線），適合輪詢間隔 >= 1s 的場景。
pub struct ModbusRtuReader {
    port: String,
    slave: u8,
}

impl ModbusRtuReader {
    pub fn new(port: impl Into<String>, slave: u8) -> Self {
        Self { port: port.into(), slave }
    }
}

#[async_trait::async_trait]
impl RegisterReader for ModbusRtuReader {
    async fn read_all(&mut self) -> Result<Vec<u16>, ReadError> {
        // 9600 8E1（偶校驗），對應協議
        let builder = tokio_serial::new(&self.port, 9600)
            .data_bits(tokio_serial::DataBits::Eight)
            .parity(tokio_serial::Parity::Even)
            .stop_bits(tokio_serial::StopBits::One)
            .timeout(std::time::Duration::from_millis(1000));
        let stream = SerialStream::open(&builder)
            .map_err(|e| ReadError::Connect(e.to_string()))?;
        let mut ctx = rtu::attach_slave(stream, Slave(self.slave));
        let regs = ctx
            .read_holding_registers(REGISTER_START, REGISTER_COUNT)
            .await
            .map_err(|e| ReadError::Read(e.to_string()))?
            .map_err(|e| ReadError::Read(format!("modbus 例外: {e:?}")))?;
        Ok(regs)
    }
}

/// 測試用：依腳本回傳資料或錯誤。
#[cfg(test)]
pub struct FakeReader {
    pub responses: std::collections::VecDeque<Result<Vec<u16>, ReadError>>,
}

#[cfg(test)]
#[async_trait::async_trait]
impl RegisterReader for FakeReader {
    async fn read_all(&mut self) -> Result<Vec<u16>, ReadError> {
        self.responses
            .pop_front()
            .unwrap_or_else(|| Err(ReadError::Read("腳本用盡".into())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn fake_reader_returns_scripted() {
        let mut r = FakeReader {
            responses: std::collections::VecDeque::from(vec![
                Ok(vec![0u16; REGISTER_COUNT as usize]),
                Err(ReadError::Read("逾時".into())),
            ]),
        };
        assert!(r.read_all().await.is_ok());
        assert!(r.read_all().await.is_err());
    }
}

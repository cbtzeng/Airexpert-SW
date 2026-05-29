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

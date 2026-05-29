//! 執行期共享狀態，供 get_status command 回傳。

use crate::protocol::Reading;
use serde::Serialize;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnState {
    Disconnected,
    Connecting,
    Polling,
    Reconnecting,
}

#[derive(Default, Serialize, Clone)]
pub struct StatusSnapshot {
    pub conn: Option<ConnState>,
    pub latest: Option<Reading>,
    pub uploaded_count: u64,
    pub buffered_count: u64,
    pub last_upload_iso: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Default)]
pub struct AppState {
    pub status: Mutex<StatusSnapshot>,
    /// pipeline 是否該執行（stop 時設 false）。
    pub running: Mutex<bool>,
}

impl AppState {
    pub fn set_conn(&self, c: ConnState) {
        self.status.lock().unwrap().conn = Some(c);
    }
    pub fn snapshot(&self) -> StatusSnapshot {
        self.status.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_reflects_conn_state() {
        let s = AppState::default();
        s.set_conn(ConnState::Polling);
        assert_eq!(s.snapshot().conn, Some(ConnState::Polling));
    }

    #[test]
    fn default_snapshot_is_empty() {
        let s = AppState::default();
        let snap = s.snapshot();
        assert_eq!(snap.uploaded_count, 0);
        assert!(snap.latest.is_none());
    }
}

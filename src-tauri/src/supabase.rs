//! Supabase（PostgREST）上傳。anon key + insert-only RLS。

use crate::protocol::Reading;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Machine {
    pub id: Uuid,
    pub name: String,
    pub model: String,
    pub modbus_address: u8,
}

#[derive(Debug, thiserror::Error)]
pub enum UploadError {
    #[error("HTTP {status}: {body}")]
    Http { status: u16, body: String },
    #[error("傳輸錯誤: {0}")]
    Transport(String),
}

/// 把 machine 列組成 PostgREST 的 JSON。
pub fn machine_payload(m: &Machine) -> Value {
    json!({
        "id": m.id,
        "name": m.name,
        "model": m.model,
        "modbus_address": m.modbus_address,
    })
}

/// 把一筆讀數組成 readings 列的 JSON（整理欄 + raw 備份）。
/// 僅含精選欄位；其餘暫存器（fan_current、軸承油分壓差、各 VFD 輸出等）全部保留在 raw，
/// 需要時可從 raw 重算。欄位須與 supabase/schema.sql 的 readings 表一致。
pub fn reading_payload(machine_id: Uuid, r: &Reading, ts: DateTime<Utc>) -> Value {
    json!({
        "machine_id": machine_id,
        "ts": ts.to_rfc3339(),
        "discharge_temp_c": r.discharge_temp_c,
        "front_bearing_c": r.front_bearing_c,
        "rear_bearing_c": r.rear_bearing_c,
        "supply_pressure_mpa": r.supply_pressure_mpa,
        "system_pressure_mpa": r.system_pressure_mpa,
        "voltage_v": r.voltage_v,
        "main_current_a": r.main_current_a,
        "main_current_b": r.main_current_b,
        "main_current_c": r.main_current_c,
        "main_power_kw": r.main_power_kw,
        "fan_power_kw": r.fan_power_kw,
        "main_energy_raw": r.main_energy_raw,
        "fan_energy_raw": r.fan_energy_raw,
        "run_hours": r.run_hours,
        "load_hours": r.load_hours,
        "main_rpm": r.main_rpm,
        "fan_rpm": r.fan_rpm,
        "run_state": r.run_state,
        "run_state_text": r.run_state_text,
        "warning_code": r.warning_code,
        "fault_code": r.fault_code,
        "fault_text": r.fault_text,
        "raw": r.raw,
    })
}

/// 上傳介面。pipeline 依賴此 trait，測試時可換成假物件。
#[async_trait::async_trait]
pub trait Uploader: Send + Sync {
    async fn ensure_machine(&self, m: &Machine) -> Result<(), UploadError>;
    async fn upload_reading(
        &self,
        machine_id: Uuid,
        r: &Reading,
        ts: DateTime<Utc>,
    ) -> Result<(), UploadError>;
    /// 直接上傳已序列化的 readings JSON（補傳 outbox 用）。
    async fn upload_raw(&self, table: &str, body: &str) -> Result<(), UploadError>;
}

pub struct SupabaseUploader {
    client: reqwest::Client,
    base_url: String,
    anon_key: String,
}

impl SupabaseUploader {
    pub fn new(base_url: impl Into<String>, anon_key: impl Into<String>) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            anon_key: anon_key.into(),
        }
    }

    async fn post(&self, table: &str, body: String, prefer: &str) -> Result<(), UploadError> {
        let url = format!("{}/rest/v1/{}", self.base_url, table);
        let resp = self
            .client
            .post(&url)
            .header("apikey", &self.anon_key)
            .header("Authorization", format!("Bearer {}", self.anon_key))
            .header("Content-Type", "application/json")
            .header("Prefer", prefer)
            .body(body)
            .send()
            .await
            .map_err(|e| UploadError::Transport(e.to_string()))?;
        let status = resp.status();
        if status.is_success() {
            Ok(())
        } else {
            let body = resp.text().await.unwrap_or_default();
            Err(UploadError::Http { status: status.as_u16(), body })
        }
    }
}

#[async_trait::async_trait]
impl Uploader for SupabaseUploader {
    async fn ensure_machine(&self, m: &Machine) -> Result<(), UploadError> {
        // 重複 id 忽略，不報錯
        self.post("machines", machine_payload(m).to_string(), "resolution=ignore-duplicates")
            .await
    }

    async fn upload_reading(
        &self,
        machine_id: Uuid,
        r: &Reading,
        ts: DateTime<Utc>,
    ) -> Result<(), UploadError> {
        self.post("readings", reading_payload(machine_id, r, ts).to_string(), "return=minimal")
            .await
    }

    async fn upload_raw(&self, table: &str, body: &str) -> Result<(), UploadError> {
        self.post(table, body.to_string(), "return=minimal").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_reading() -> Reading {
        let regs = vec![0u16; crate::protocol::REGISTER_COUNT as usize];
        crate::protocol::decode(&regs).unwrap()
    }

    #[test]
    fn machine_payload_has_id_and_name() {
        let m = Machine { id: Uuid::nil(), name: "A1".into(), model: "6080".into(), modbus_address: 1 };
        let p = machine_payload(&m);
        assert_eq!(p["name"], "A1");
        assert_eq!(p["modbus_address"], 1);
        assert_eq!(p["id"], serde_json::json!(Uuid::nil()));
        assert_eq!(p["model"], "6080");
    }

    #[test]
    fn reading_payload_has_machine_and_ts_and_raw() {
        let id = Uuid::new_v4();
        let ts = "2026-05-29T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let p = reading_payload(id, &sample_reading(), ts);
        assert_eq!(p["machine_id"], serde_json::json!(id));
        assert_eq!(p["ts"], "2026-05-29T12:00:00+00:00");
        assert!(p["raw"].is_array());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn upload_reading_posts_to_readings_endpoint() {
        let server = httpmock::MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(httpmock::Method::POST)
                .path("/rest/v1/readings")
                .header("apikey", "testkey")
                .body_contains("machine_id");
            then.status(201);
        });
        let up = SupabaseUploader::new(server.base_url(), "testkey");
        let ts = "2026-05-29T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        up.upload_reading(Uuid::new_v4(), &sample_reading(), ts).await.unwrap();
        mock.assert();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn http_error_maps_to_upload_error() {
        let server = httpmock::MockServer::start();
        server.mock(|when, then| {
            when.method(httpmock::Method::POST).path("/rest/v1/readings");
            then.status(401).body("no");
        });
        let up = SupabaseUploader::new(server.base_url(), "bad");
        let ts = Utc::now();
        let err = up.upload_reading(Uuid::new_v4(), &sample_reading(), ts).await.unwrap_err();
        assert!(matches!(err, UploadError::Http { status: 401, .. }));
    }
}

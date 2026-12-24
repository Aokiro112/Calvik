pub mod providers;
pub mod sandbox;

use async_trait::async_trait;
use calvik_core::error::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboundMessageRequest {
    pub channel: String,
    pub from_addr: String,
    pub to_addr: String,
    pub body: String,
    pub segments: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdapterDeliveryResult {
    pub adapter_name: String,
    pub delivery_mode: String, // "simulated" for sandbox, "live_carrier" for real provider
    pub provider_sid: String,
    pub status: String, // "sent" | "delivered" | "failed"
    pub carrier_cost_micros: i64,
    pub raw_response: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboundSipDialRequest {
    pub call_id: String,
    pub from_addr: String,
    pub to_addr: String,
    pub sip_uri: String,
    pub trunk_provider: String,
    pub livekit_room: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SipDialResult {
    pub sip_status: u16,
    pub q850_cause: String,
    pub provider_call_id: String,
    pub answered: bool,
    pub setup_latency_ms: i32,
    pub delivery_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LookupResult {
    pub e164_number: String,
    pub country_code: String,
    pub carrier_name: String,
    pub line_type: String,
    pub is_valid: bool,
    pub risk_level: String,
    pub source_mode: String,
}

#[async_trait]
pub trait MessagingProvider: Send + Sync {
    fn name(&self) -> &'static str;
    async fn send_message(
        &self,
        req: &OutboundMessageRequest,
        creds: Option<&Value>,
    ) -> Result<AdapterDeliveryResult>;
}

#[async_trait]
pub trait SipTrunkProvider: Send + Sync {
    fn name(&self) -> &'static str;
    async fn dial_sip(
        &self,
        req: &OutboundSipDialRequest,
        creds: Option<&Value>,
    ) -> Result<SipDialResult>;
}

#[async_trait]
pub trait LookupProvider: Send + Sync {
    async fn lookup_number(&self, e164: &str, creds: Option<&Value>) -> Result<LookupResult>;
}

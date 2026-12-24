use crate::{
    AdapterDeliveryResult, LookupProvider, LookupResult, MessagingProvider,
    OutboundMessageRequest, OutboundSipDialRequest, SipDialResult, SipTrunkProvider,
};
use async_trait::async_trait;
use calvik_core::error::Result;
use calvik_core::id::prefixed_id;
use serde_json::Value;
use std::time::Instant;

/// Explicit test/sandbox adapter: NEVER claims real carrier delivery (`delivery_mode = "simulated"`).
/// Supports deterministic failure injection for testing crankback, retries, and DLQ paths cleanly:
/// - SIP URI containing `fail503` simulates `503 Service Unavailable` (triggers SIP failover)
/// - SIP URI containing `busy486` simulates `486 Busy Here` (terminal callee reject, no failover)
/// - Message recipient `+15005550009` simulates carrier bounce (`failed`)
pub struct SandboxAdapter;

#[async_trait]
impl MessagingProvider for SandboxAdapter {
    fn name(&self) -> &'static str {
        "sandbox"
    }

    async fn send_message(
        &self,
        req: &OutboundMessageRequest,
        _creds: Option<&Value>,
    ) -> Result<AdapterDeliveryResult> {
        if req.to_addr == "+15005550009" {
            return Ok(AdapterDeliveryResult {
                adapter_name: "sandbox".into(),
                delivery_mode: "simulated".into(),
                provider_sid: prefixed_id("sbx_err"),
                status: "failed".into(),
                carrier_cost_micros: 0,
                raw_response: serde_json::json!({
                    "simulated": true,
                    "error": "sandbox magic number +15005550009 simulated carrier rejection"
                }),
            });
        }

        let unit_cost = if req.channel == "whatsapp" { 5000 } else { 8000 };
        Ok(AdapterDeliveryResult {
            adapter_name: "sandbox".into(),
            delivery_mode: "simulated".into(),
            provider_sid: prefixed_id("sbx_msg"),
            status: "delivered".into(),
            carrier_cost_micros: unit_cost * (req.segments.max(1) as i64),
            raw_response: serde_json::json!({
                "simulated": true,
                "note": "No live carrier credentials configured; simulated sandbox delivery",
                "channel": req.channel,
                "to": req.to_addr
            }),
        })
    }
}

#[async_trait]
impl SipTrunkProvider for SandboxAdapter {
    fn name(&self) -> &'static str {
        "sandbox-sip"
    }

    async fn dial_sip(
        &self,
        req: &OutboundSipDialRequest,
        _creds: Option<&Value>,
    ) -> Result<SipDialResult> {
        let start = Instant::now();
        let uri_lower = req.sip_uri.to_ascii_lowercase();
        let to_lower = req.to_addr.to_ascii_lowercase();

        if uri_lower.contains("fail503") || to_lower.ends_with("0503") {
            return Ok(SipDialResult {
                sip_status: 503,
                q850_cause: "34 No circuit/channel available".into(),
                provider_call_id: prefixed_id("sbx_sip"),
                answered: false,
                setup_latency_ms: start.elapsed().as_millis().max(12) as i32,
                delivery_mode: "simulated".into(),
            });
        }
        if uri_lower.contains("fail504") || to_lower.ends_with("0504") {
            return Ok(SipDialResult {
                sip_status: 504,
                q850_cause: "102 Recovery on timer expiry".into(),
                provider_call_id: prefixed_id("sbx_sip"),
                answered: false,
                setup_latency_ms: start.elapsed().as_millis().max(45) as i32,
                delivery_mode: "simulated".into(),
            });
        }
        if uri_lower.contains("busy486") || to_lower.ends_with("0486") {
            return Ok(SipDialResult {
                sip_status: 486,
                q850_cause: "17 User busy".into(),
                provider_call_id: prefixed_id("sbx_sip"),
                answered: false,
                setup_latency_ms: start.elapsed().as_millis().max(18) as i32,
                delivery_mode: "simulated".into(),
            });
        }

        Ok(SipDialResult {
            sip_status: 200,
            q850_cause: "16 Normal call clearing".into(),
            provider_call_id: prefixed_id("sbx_sip"),
            answered: true,
            setup_latency_ms: start.elapsed().as_millis().max(25) as i32,
            delivery_mode: "simulated".into(),
        })
    }
}

#[async_trait]
impl LookupProvider for SandboxAdapter {
    async fn lookup_number(&self, e164: &str, _creds: Option<&Value>) -> Result<LookupResult> {
        let country_code = if e164.starts_with("+91") {
            "IN"
        } else if e164.starts_with("+44") {
            "GB"
        } else if e164.starts_with("+1") {
            "US"
        } else {
            "INTL"
        };
        let carrier_name = match country_code {
            "IN" => "Sandbox Telecom India",
            "US" => "Sandbox Wireless US",
            "GB" => "Sandbox UK Carrier",
            _ => "Sandbox Global Carrier",
        };
        Ok(LookupResult {
            e164_number: e164.to_string(),
            country_code: country_code.to_string(),
            carrier_name: carrier_name.to_string(),
            line_type: "mobile".to_string(),
            is_valid: true,
            risk_level: if e164.ends_with("9999") { "high".into() } else { "low".into() },
            source_mode: "simulated".into(),
        })
    }
}

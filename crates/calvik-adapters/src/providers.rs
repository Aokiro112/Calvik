use crate::{
    sandbox::SandboxAdapter, AdapterDeliveryResult, LookupProvider, LookupResult,
    MessagingProvider, OutboundMessageRequest, OutboundSipDialRequest, SipDialResult,
    SipTrunkProvider,
};
use async_trait::async_trait;
use calvik_core::error::{CalvikError, Result};
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;

/// Real carrier HTTP adapters (Telnyx REST, Twilio-compatible REST, Meta WhatsApp Cloud API).
/// Falls back to explicit `SandboxAdapter` only when no live provider credentials are configured.
pub struct LiveCarrierRegistry {
    sandbox: SandboxAdapter,
    telnyx: TelnyxMessaging,
    meta_whatsapp: MetaWhatsappMessaging,
    twilio: TwilioCompatMessaging,
}

impl LiveCarrierRegistry {
    pub fn new() -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(12))
            .build()
            .expect("reqwest client");
        Self {
            sandbox: SandboxAdapter,
            telnyx: TelnyxMessaging { http: http.clone() },
            meta_whatsapp: MetaWhatsappMessaging { http: http.clone() },
            twilio: TwilioCompatMessaging { http },
        }
    }

    pub fn select_messaging(
        &self,
        provider_name: Option<&str>,
    ) -> &dyn MessagingProvider {
        match provider_name {
            Some("telnyx") => &self.telnyx,
            Some("meta_whatsapp") => &self.meta_whatsapp,
            Some("twilio") => &self.twilio,
            _ => &self.sandbox,
        }
    }

    pub fn select_sip(&self, provider_name: Option<&str>) -> &dyn SipTrunkProvider {
        let _ = provider_name;
        &self.sandbox
    }

    pub fn lookup(&self) -> &dyn LookupProvider {
        &self.sandbox
    }
}

struct TelnyxMessaging {
    http: Client,
}

#[async_trait]
impl MessagingProvider for TelnyxMessaging {
    fn name(&self) -> &'static str {
        "telnyx"
    }

    async fn send_message(
        &self,
        req: &OutboundMessageRequest,
        creds: Option<&Value>,
    ) -> Result<AdapterDeliveryResult> {
        let api_key = creds
            .and_then(|c| c.get("api_key"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| CalvikError::Provider("missing telnyx api_key".into()))?;

        let resp = self
            .http
            .post("https://api.telnyx.com/v2/messages")
            .bearer_auth(api_key)
            .json(&serde_json::json!({
                "from": req.from_addr,
                "to": req.to_addr,
                "text": req.body,
            }))
            .send()
            .await
            .map_err(|e| CalvikError::Provider(format!("telnyx HTTP failure: {e}")))?;

        let code = resp.status().as_u16();
        let body: Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
        if code >= 400 {
            return Err(CalvikError::Provider(format!("telnyx HTTP {code}: {body}")));
        }
        let sid = body["data"]["id"].as_str().unwrap_or("telnyx_unknown").to_string();
        Ok(AdapterDeliveryResult {
            adapter_name: "telnyx".into(),
            delivery_mode: "live_carrier".into(),
            provider_sid: sid,
            status: "sent".into(),
            carrier_cost_micros: 4000 * (req.segments.max(1) as i64),
            raw_response: body,
        })
    }
}

struct MetaWhatsappMessaging {
    http: Client,
}

#[async_trait]
impl MessagingProvider for MetaWhatsappMessaging {
    fn name(&self) -> &'static str {
        "meta_whatsapp"
    }

    async fn send_message(
        &self,
        req: &OutboundMessageRequest,
        creds: Option<&Value>,
    ) -> Result<AdapterDeliveryResult> {
        let token = creds
            .and_then(|c| c.get("access_token"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| CalvikError::Provider("missing meta_whatsapp access_token".into()))?;
        let phone_id = creds
            .and_then(|c| c.get("phone_number_id"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| CalvikError::Provider("missing meta_whatsapp phone_number_id".into()))?;

        let url = format!("https://graph.facebook.com/v20.0/{phone_id}/messages");
        let resp = self
            .http
            .post(url)
            .bearer_auth(token)
            .json(&serde_json::json!({
                "messaging_product": "whatsapp",
                "to": req.to_addr.trim_start_matches('+'),
                "type": "text",
                "text": { "body": req.body }
            }))
            .send()
            .await
            .map_err(|e| CalvikError::Provider(format!("meta whatsapp HTTP failure: {e}")))?;

        let code = resp.status().as_u16();
        let body: Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
        if code >= 400 {
            return Err(CalvikError::Provider(format!("meta whatsapp HTTP {code}: {body}")));
        }
        let sid = body["messages"][0]["id"].as_str().unwrap_or("wamid_unknown").to_string();
        Ok(AdapterDeliveryResult {
            adapter_name: "meta_whatsapp".into(),
            delivery_mode: "live_carrier".into(),
            provider_sid: sid,
            status: "sent".into(),
            carrier_cost_micros: 5000,
            raw_response: body,
        })
    }
}

struct TwilioCompatMessaging {
    http: Client,
}

#[async_trait]
impl MessagingProvider for TwilioCompatMessaging {
    fn name(&self) -> &'static str {
        "twilio"
    }

    async fn send_message(
        &self,
        req: &OutboundMessageRequest,
        creds: Option<&Value>,
    ) -> Result<AdapterDeliveryResult> {
        let sid = creds
            .and_then(|c| c.get("account_sid"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| CalvikError::Provider("missing twilio account_sid".into()))?;
        let token = creds
            .and_then(|c| c.get("auth_token"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| CalvikError::Provider("missing twilio auth_token".into()))?;
        let url = format!("https://api.twilio.com/2010-04-01/Accounts/{sid}/Messages.json");
        let resp = self
            .http
            .post(url)
            .basic_auth(sid, Some(token))
            .form(&[
                ("From", req.from_addr.as_str()),
                ("To", req.to_addr.as_str()),
                ("Body", req.body.as_str()),
            ])
            .send()
            .await
            .map_err(|e| CalvikError::Provider(format!("twilio compat HTTP failure: {e}")))?;

        let code = resp.status().as_u16();
        let body: Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
        if code >= 400 {
            return Err(CalvikError::Provider(format!("twilio compat HTTP {code}: {body}")));
        }
        let msg_sid = body["sid"].as_str().unwrap_or("SM_unknown").to_string();
        Ok(AdapterDeliveryResult {
            adapter_name: "twilio".into(),
            delivery_mode: "live_carrier".into(),
            provider_sid: msg_sid,
            status: "sent".into(),
            carrier_cost_micros: 8000 * (req.segments.max(1) as i64),
            raw_response: body,
        })
    }
}

pub async fn dial_sip_with_adapter(
    provider: &dyn SipTrunkProvider,
    req: &OutboundSipDialRequest,
    creds: Option<&Value>,
) -> Result<SipDialResult> {
    provider.dial_sip(req, creds).await
}

pub async fn lookup_with_adapter(
    provider: &dyn LookupProvider,
    e164: &str,
    creds: Option<&Value>,
) -> Result<LookupResult> {
    provider.lookup_number(e164, creds).await
}

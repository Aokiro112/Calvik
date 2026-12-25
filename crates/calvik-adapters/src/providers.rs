use crate::mock::{MockLookupProvider, MockMessagingProvider, MockSipTrunkProvider};
use crate::{
    AdapterDeliveryResult, LookupProvider, LookupResult, MessagingProvider,
    OutboundMessageRequest, OutboundSipDialRequest, ProviderCapabilities, SipDialResult,
    SipTrunkProvider,
};
use async_trait::async_trait;
use calvik_core::error::{CalvikError, Result};
use reqwest::Client;
use serde_json::Value;
use std::time::{Duration, Instant};

/// Live carrier & telecom HTTP registry (Telnyx REST, Twilio REST, Meta WhatsApp Cloud API),
/// plus explicit non-production `mock` simulator adapters when `allow_mock` is true.
pub struct LiveCarrierRegistry {
    telnyx_msg: TelnyxMessaging,
    meta_whatsapp: MetaWhatsappMessaging,
    twilio_msg: TwilioCompatMessaging,
    telnyx_sip: TelnyxSip,
    twilio_sip: TwilioSip,
    telnyx_lookup: TelnyxLookup,
    twilio_lookup: TwilioLookup,
    mock_msg: MockMessagingProvider,
    mock_sip: MockSipTrunkProvider,
    mock_lookup: MockLookupProvider,
    allow_mock: bool,
}

impl Default for LiveCarrierRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveCarrierRegistry {
    pub fn new() -> Self {
        Self::with_mock_enabled(false)
    }

    pub fn with_mock_enabled(allow_mock: bool) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(12))
            .build()
            .expect("reqwest client");
        Self {
            telnyx_msg: TelnyxMessaging { http: http.clone(), allow_base_override: allow_mock },
            meta_whatsapp: MetaWhatsappMessaging { http: http.clone(), allow_base_override: allow_mock },
            twilio_msg: TwilioCompatMessaging { http: http.clone(), allow_base_override: allow_mock },
            telnyx_sip: TelnyxSip { http: http.clone(), allow_base_override: allow_mock },
            twilio_sip: TwilioSip { http: http.clone(), allow_base_override: allow_mock },
            telnyx_lookup: TelnyxLookup { http: http.clone(), allow_base_override: allow_mock },
            twilio_lookup: TwilioLookup { http, allow_base_override: allow_mock },
            mock_msg: MockMessagingProvider,
            mock_sip: MockSipTrunkProvider,
            mock_lookup: MockLookupProvider,
            allow_mock,
        }
    }

    pub fn mock_enabled(&self) -> bool {
        self.allow_mock
    }

    pub fn capabilities(&self) -> Vec<ProviderCapabilities> {
        let mut list = vec![
            ProviderCapabilities {
                provider: "telnyx".into(),
                channels: vec!["sms".into(), "voice".into(), "lookup".into()],
                supports_templates: false,
                supports_media: true,
                supports_inbound_webhooks: true,
                supports_lookup: true,
                supports_sip_trunk: true,
                native_signature_scheme: "ed25519 (telnyx-signature-ed25519 + telnyx-timestamp)".into(),
                rate_limit_rps: 50,
                simulated: false,
            },
            ProviderCapabilities {
                provider: "twilio".into(),
                channels: vec!["sms".into(), "voice".into(), "lookup".into()],
                supports_templates: false,
                supports_media: true,
                supports_inbound_webhooks: true,
                supports_lookup: true,
                supports_sip_trunk: true,
                native_signature_scheme: "hmac-sha1 (X-Twilio-Signature)".into(),
                rate_limit_rps: 100,
                simulated: false,
            },
            ProviderCapabilities {
                provider: "meta_whatsapp".into(),
                channels: vec!["whatsapp".into()],
                supports_templates: true,
                supports_media: true,
                supports_inbound_webhooks: true,
                supports_lookup: false,
                supports_sip_trunk: false,
                native_signature_scheme: "hmac-sha256 (X-Hub-Signature-256 + hub.challenge)".into(),
                rate_limit_rps: 80,
                simulated: false,
            },
        ];
        if self.allow_mock {
            list.push(ProviderCapabilities {
                provider: "mock".into(),
                channels: vec!["sms".into(), "whatsapp".into(), "voice".into(), "lookup".into()],
                supports_templates: true,
                supports_media: true,
                supports_inbound_webhooks: true,
                supports_lookup: true,
                supports_sip_trunk: true,
                native_signature_scheme: "hmac-sha256 (X-Calvik-Signature mock secret)".into(),
                rate_limit_rps: 1000,
                simulated: true,
            });
        }
        list
    }

    pub fn select_messaging(&self, provider_name: Option<&str>) -> Result<&dyn MessagingProvider> {
        match provider_name {
            Some("mock") | Some("sandbox") => {
                if self.allow_mock {
                    Ok(&self.mock_msg)
                } else {
                    Err(CalvikError::Provider(
                        "mock messaging provider is disabled in production mode".into(),
                    ))
                }
            }
            Some("telnyx") => Ok(&self.telnyx_msg),
            Some("meta_whatsapp") => Ok(&self.meta_whatsapp),
            Some("twilio") => Ok(&self.twilio_msg),
            Some(other) => Err(CalvikError::Provider(format!(
                "unsupported messaging provider '{other}'; configure telnyx, twilio, meta_whatsapp, or mock (dev/test) in Providers Vault"
            ))),
            None => Err(CalvikError::Provider(
                "no active messaging provider credentials configured in Providers Vault (/providers)".into(),
            )),
        }
    }

    pub fn select_sip(&self, provider_name: Option<&str>) -> Result<&dyn SipTrunkProvider> {
        match provider_name {
            Some("mock") | Some("sandbox") => {
                if self.allow_mock {
                    Ok(&self.mock_sip)
                } else {
                    Err(CalvikError::Provider(
                        "mock SIP provider is disabled in production mode".into(),
                    ))
                }
            }
            Some("telnyx") => Ok(&self.telnyx_sip),
            Some("twilio") => Ok(&self.twilio_sip),
            Some(other) => Err(CalvikError::Provider(format!(
                "unsupported SIP/voice provider '{other}'; configure telnyx, twilio, or mock (dev/test) credentials in Providers Vault (/providers)"
            ))),
            None => Err(CalvikError::Provider(
                "no active voice/SIP carrier credentials configured in Providers Vault (/providers)".into(),
            )),
        }
    }

    pub fn select_lookup(&self, provider_name: Option<&str>) -> Result<&dyn LookupProvider> {
        match provider_name {
            Some("mock") | Some("sandbox") => {
                if self.allow_mock {
                    Ok(&self.mock_lookup)
                } else {
                    Err(CalvikError::Provider(
                        "mock lookup provider is disabled in production mode".into(),
                    ))
                }
            }
            Some("twilio") => Ok(&self.twilio_lookup),
            Some("telnyx") => Ok(&self.telnyx_lookup),
            Some(other) => Err(CalvikError::Provider(format!(
                "unsupported lookup provider '{other}'; configure twilio, telnyx, or mock (dev/test) credentials in Providers Vault"
            ))),
            None => Err(CalvikError::Provider(
                "no active lookup/carrier credentials configured in Providers Vault (/providers)".into(),
            )),
        }
    }

    pub async fn fetch_meta_media(&self, media_id: &str, creds: &Value) -> Result<(String, Vec<u8>)> {
        self.meta_whatsapp.fetch_media(media_id, creds).await
    }
}

fn resolve_base_url(creds: Option<&Value>, default_url: &str, allow_override: bool) -> String {
    if allow_override {
        if let Some(custom) = creds
            .and_then(|c| c.get("api_base_url"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        {
            return custom.trim_end_matches('/').to_string();
        }
    }
    default_url.to_string()
}

fn is_retryable_status(code: u16) -> bool {
    matches!(code, 429 | 500 | 502 | 503 | 504)
}

async fn send_with_retry<F, Fut>(provider: &str, mut op: F) -> Result<(u16, Value)>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = std::result::Result<reqwest::Response, reqwest::Error>>,
{
    let mut attempt = 0u8;
    loop {
        attempt += 1;
        match op().await {
            Ok(resp) => {
                let code = resp.status().as_u16();
                let body: Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
                if is_retryable_status(code) && attempt < 3 {
                    tokio::time::sleep(Duration::from_millis(50 * attempt as u64)).await;
                    continue;
                }
                return Ok((code, body));
            }
            Err(e) => {
                if attempt < 3 && (e.is_timeout() || e.is_connect()) {
                    tokio::time::sleep(Duration::from_millis(50 * attempt as u64)).await;
                    continue;
                }
                return Err(CalvikError::Provider(format!("{provider} HTTP failure: {e}")));
            }
        }
    }
}

struct TelnyxMessaging {
    http: Client,
    allow_base_override: bool,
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
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing telnyx api_key".into()))?;
        let base = resolve_base_url(creds, "https://api.telnyx.com", self.allow_base_override);
        let url = format!("{base}/v2/messages");

        let (code, body) = send_with_retry("telnyx", || {
            self.http
                .post(&url)
                .bearer_auth(api_key)
                .json(&serde_json::json!({
                    "from": req.from_addr,
                    "to": req.to_addr,
                    "text": req.body,
                }))
                .send()
        })
        .await?;

        if code >= 400 {
            return Err(CalvikError::Provider(format!("telnyx HTTP {code}: {body}")));
        }
        let sid = body["data"]["id"].as_str().unwrap_or("telnyx_unknown").to_string();
        Ok(AdapterDeliveryResult {
            adapter_name: "telnyx".into(),
            delivery_mode: if self.allow_base_override && base != "https://api.telnyx.com" {
                "contract_test".into()
            } else {
                "live_carrier".into()
            },
            provider_sid: sid,
            status: "sent".into(),
            carrier_cost_micros: 4000 * (req.segments.max(1) as i64),
            raw_response: body,
        })
    }
}

struct MetaWhatsappMessaging {
    http: Client,
    allow_base_override: bool,
}

impl MetaWhatsappMessaging {
    async fn fetch_media(&self, media_id: &str, creds: &Value) -> Result<(String, Vec<u8>)> {
        let token = creds
            .get("access_token")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing meta_whatsapp access_token".into()))?;
        let base = resolve_base_url(Some(creds), "https://graph.facebook.com", self.allow_base_override);
        let meta_url = format!("{base}/v20.0/{media_id}");
        let meta_resp = self
            .http
            .get(&meta_url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| CalvikError::Provider(format!("meta media lookup failure: {e}")))?;
        let code = meta_resp.status().as_u16();
        let meta_json: Value = meta_resp.json().await.unwrap_or_default();
        if code >= 400 {
            return Err(CalvikError::Provider(format!("meta media HTTP {code}: {meta_json}")));
        }
        let dl_url = meta_json["url"]
            .as_str()
            .ok_or_else(|| CalvikError::Provider("meta media response missing 'url'".into()))?;
        let mime = meta_json["mime_type"]
            .as_str()
            .unwrap_or("application/octet-stream")
            .to_string();
        let bytes_resp = self
            .http
            .get(dl_url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| CalvikError::Provider(format!("meta media download failure: {e}")))?;
        if !bytes_resp.status().is_success() {
            return Err(CalvikError::Provider(format!(
                "meta media download HTTP {}",
                bytes_resp.status().as_u16()
            )));
        }
        let bytes = bytes_resp
            .bytes()
            .await
            .map_err(|e| CalvikError::Provider(format!("meta media read failure: {e}")))?
            .to_vec();
        Ok((mime, bytes))
    }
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
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing meta_whatsapp access_token".into()))?;
        let phone_id = creds
            .and_then(|c| c.get("phone_number_id"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing meta_whatsapp phone_number_id".into()))?;

        let base = resolve_base_url(creds, "https://graph.facebook.com", self.allow_base_override);
        let url = format!("{base}/v20.0/{phone_id}/messages");
        let payload = if let Some(ref tpl) = req.template_name {
            let params: Vec<Value> = req
                .template_variables
                .clone()
                .unwrap_or_default()
                .into_iter()
                .map(|v| serde_json::json!({ "type": "text", "text": v }))
                .collect();
            serde_json::json!({
                "messaging_product": "whatsapp",
                "to": req.to_addr.trim_start_matches('+'),
                "type": "template",
                "template": {
                    "name": tpl,
                    "language": { "code": "en_US" },
                    "components": [{ "type": "body", "parameters": params }]
                }
            })
        } else if let (Some(ref mtype), Some(ref murl)) = (&req.media_type, &req.media_url) {
            let mkey = mtype.to_ascii_lowercase();
            let mut media_obj = serde_json::json!({ "link": murl, "caption": req.body });
            if mkey == "document" {
                if let Some(ref fname) = req.media_filename {
                    media_obj["filename"] = serde_json::json!(fname);
                }
            }
            serde_json::json!({
                "messaging_product": "whatsapp",
                "to": req.to_addr.trim_start_matches('+'),
                "type": mkey,
                mkey: media_obj
            })
        } else {
            serde_json::json!({
                "messaging_product": "whatsapp",
                "to": req.to_addr.trim_start_matches('+'),
                "type": "text",
                "text": { "body": req.body }
            })
        };

        let (code, body) = send_with_retry("meta_whatsapp", || {
            self.http.post(&url).bearer_auth(token).json(&payload).send()
        })
        .await?;

        if code >= 400 {
            return Err(CalvikError::Provider(format!("meta whatsapp HTTP {code}: {body}")));
        }
        let sid = body["messages"][0]["id"].as_str().unwrap_or("wamid_unknown").to_string();
        Ok(AdapterDeliveryResult {
            adapter_name: "meta_whatsapp".into(),
            delivery_mode: if self.allow_base_override && base != "https://graph.facebook.com" {
                "contract_test".into()
            } else {
                "live_carrier".into()
            },
            provider_sid: sid,
            status: "sent".into(),
            carrier_cost_micros: 5000,
            raw_response: body,
        })
    }
}

struct TwilioCompatMessaging {
    http: Client,
    allow_base_override: bool,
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
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing twilio account_sid".into()))?;
        let token = creds
            .and_then(|c| c.get("auth_token"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing twilio auth_token".into()))?;
        let base = resolve_base_url(creds, "https://api.twilio.com", self.allow_base_override);
        let url = format!("{base}/2010-04-01/Accounts/{sid}/Messages.json");

        let (code, body) = send_with_retry("twilio", || {
            self.http
                .post(&url)
                .basic_auth(sid, Some(token))
                .form(&[
                    ("From", req.from_addr.as_str()),
                    ("To", req.to_addr.as_str()),
                    ("Body", req.body.as_str()),
                ])
                .send()
        })
        .await?;

        if code >= 400 {
            return Err(CalvikError::Provider(format!("twilio compat HTTP {code}: {body}")));
        }
        let msg_sid = body["sid"].as_str().unwrap_or("SM_unknown").to_string();
        Ok(AdapterDeliveryResult {
            adapter_name: "twilio".into(),
            delivery_mode: if self.allow_base_override && base != "https://api.twilio.com" {
                "contract_test".into()
            } else {
                "live_carrier".into()
            },
            provider_sid: msg_sid,
            status: "sent".into(),
            carrier_cost_micros: 8000 * (req.segments.max(1) as i64),
            raw_response: body,
        })
    }
}

struct TelnyxSip {
    http: Client,
    allow_base_override: bool,
}

#[async_trait]
impl SipTrunkProvider for TelnyxSip {
    fn name(&self) -> &'static str {
        "telnyx"
    }

    async fn dial_sip(
        &self,
        req: &OutboundSipDialRequest,
        creds: Option<&Value>,
    ) -> Result<SipDialResult> {
        let start = Instant::now();
        let api_key = creds
            .and_then(|c| c.get("api_key"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing telnyx api_key for SIP dial".into()))?;
        let connection_id = creds
            .and_then(|c| c.get("connection_id"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing telnyx connection_id in voice credentials".into()))?;
        let base = resolve_base_url(creds, "https://api.telnyx.com", self.allow_base_override);
        let url = format!("{base}/v2/calls");

        let resp = self
            .http
            .post(&url)
            .bearer_auth(api_key)
            .json(&serde_json::json!({
                "connection_id": connection_id,
                "to": req.to_addr,
                "from": req.from_addr,
                "client_state": req.call_id,
            }))
            .send()
            .await
            .map_err(|e| CalvikError::Provider(format!("telnyx SIP call HTTP failure: {e}")))?;

        let code = resp.status().as_u16();
        let latency = start.elapsed().as_millis() as i32;
        let body: Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
        if code >= 400 {
            return Ok(SipDialResult {
                sip_status: if code >= 500 { code } else { 502 },
                q850_cause: format!("HTTP {code}"),
                provider_call_id: String::new(),
                answered: false,
                setup_latency_ms: latency,
                rtp_packets_received: 0,
                captured_audio_wav: None,
                rtp_socket: None,
                initial_pcm_samples: Vec::new(),
                local_rtp_port: None,
                remote_rtp_addr: None,
                delivery_mode: if self.allow_base_override && base != "https://api.telnyx.com" {
                    "contract_test".into()
                } else {
                    "live_carrier".into()
                },
            });
        }

        let call_control_id = body["data"]["call_control_id"]
            .as_str()
            .unwrap_or("telnyx_call")
            .to_string();
        Ok(SipDialResult {
            sip_status: 200,
            q850_cause: "Call accepted by Telnyx Call Control".into(),
            provider_call_id: call_control_id,
            answered: true,
            setup_latency_ms: latency,
            rtp_packets_received: 0,
            captured_audio_wav: None,
            rtp_socket: None,
            initial_pcm_samples: Vec::new(),
            local_rtp_port: None,
            remote_rtp_addr: None,
            delivery_mode: if self.allow_base_override && base != "https://api.telnyx.com" {
                "contract_test".into()
            } else {
                "live_carrier".into()
            },
        })
    }
}

struct TwilioSip {
    http: Client,
    allow_base_override: bool,
}

#[async_trait]
impl SipTrunkProvider for TwilioSip {
    fn name(&self) -> &'static str {
        "twilio"
    }

    async fn dial_sip(
        &self,
        req: &OutboundSipDialRequest,
        creds: Option<&Value>,
    ) -> Result<SipDialResult> {
        let start = Instant::now();
        let sid = creds
            .and_then(|c| c.get("account_sid"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing twilio account_sid for voice dial".into()))?;
        let token = creds
            .and_then(|c| c.get("auth_token"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing twilio auth_token for voice dial".into()))?;
        let twiml_url = creds
            .and_then(|c| c.get("twiml_url"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing twilio twiml_url in voice credentials".into()))?;

        let base = resolve_base_url(creds, "https://api.twilio.com", self.allow_base_override);
        let url = format!("{base}/2010-04-01/Accounts/{sid}/Calls.json");
        let resp = self
            .http
            .post(&url)
            .basic_auth(sid, Some(token))
            .form(&[
                ("From", req.from_addr.as_str()),
                ("To", req.to_addr.as_str()),
                ("Url", twiml_url),
            ])
            .send()
            .await
            .map_err(|e| CalvikError::Provider(format!("twilio voice HTTP failure: {e}")))?;

        let code = resp.status().as_u16();
        let latency = start.elapsed().as_millis() as i32;
        let body: Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
        if code >= 400 {
            return Ok(SipDialResult {
                sip_status: if code >= 500 { code } else { 502 },
                q850_cause: format!("HTTP {code}"),
                provider_call_id: String::new(),
                answered: false,
                setup_latency_ms: latency,
                rtp_packets_received: 0,
                captured_audio_wav: None,
                rtp_socket: None,
                initial_pcm_samples: Vec::new(),
                local_rtp_port: None,
                remote_rtp_addr: None,
                delivery_mode: if self.allow_base_override && base != "https://api.twilio.com" {
                    "contract_test".into()
                } else {
                    "live_carrier".into()
                },
            });
        }

        let call_sid = body["sid"].as_str().unwrap_or("CA_unknown").to_string();
        Ok(SipDialResult {
            sip_status: 200,
            q850_cause: "Call accepted by Twilio Voice API".into(),
            provider_call_id: call_sid,
            answered: true,
            setup_latency_ms: latency,
            rtp_packets_received: 0,
            captured_audio_wav: None,
            rtp_socket: None,
            initial_pcm_samples: Vec::new(),
            local_rtp_port: None,
            remote_rtp_addr: None,
            delivery_mode: if self.allow_base_override && base != "https://api.twilio.com" {
                "contract_test".into()
            } else {
                "live_carrier".into()
            },
        })
    }
}

struct TwilioLookup {
    http: Client,
    allow_base_override: bool,
}

#[async_trait]
impl LookupProvider for TwilioLookup {
    async fn lookup_number(&self, e164: &str, creds: Option<&Value>) -> Result<LookupResult> {
        let sid = creds
            .and_then(|c| c.get("account_sid"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing twilio account_sid for lookup".into()))?;
        let token = creds
            .and_then(|c| c.get("auth_token"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing twilio auth_token for lookup".into()))?;

        let base = resolve_base_url(creds, "https://lookups.twilio.com", self.allow_base_override);
        let url = format!("{base}/v2/PhoneNumbers/{e164}?Fields=line_type_intelligence");
        let (code, body) = send_with_retry("twilio_lookup", || {
            self.http.get(&url).basic_auth(sid, Some(token)).send()
        })
        .await?;
        if code >= 400 {
            return Err(CalvikError::Provider(format!("twilio lookup HTTP {code}: {body}")));
        }

        Ok(LookupResult {
            e164_number: body["phone_number"].as_str().unwrap_or(e164).to_string(),
            country_code: body["country_code"].as_str().unwrap_or("UNKNOWN").to_string(),
            carrier_name: body["line_type_intelligence"]["carrier_name"]
                .as_str()
                .unwrap_or("unknown")
                .to_string(),
            line_type: body["line_type_intelligence"]["type"]
                .as_str()
                .unwrap_or("unknown")
                .to_string(),
            is_valid: body["valid"].as_bool().unwrap_or(false),
            risk_level: "live_verified".into(),
            source_mode: if self.allow_base_override && base != "https://lookups.twilio.com" {
                "contract_test".into()
            } else {
                "live_carrier".into()
            },
        })
    }
}

struct TelnyxLookup {
    http: Client,
    allow_base_override: bool,
}

#[async_trait]
impl LookupProvider for TelnyxLookup {
    async fn lookup_number(&self, e164: &str, creds: Option<&Value>) -> Result<LookupResult> {
        let api_key = creds
            .and_then(|c| c.get("api_key"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CalvikError::Provider("missing telnyx api_key for lookup".into()))?;

        let base = resolve_base_url(creds, "https://api.telnyx.com", self.allow_base_override);
        let url = format!("{base}/v2/number_lookup/{e164}");
        let (code, body) = send_with_retry("telnyx_lookup", || {
            self.http.get(&url).bearer_auth(api_key).send()
        })
        .await?;
        if code >= 400 {
            return Err(CalvikError::Provider(format!("telnyx lookup HTTP {code}: {body}")));
        }
        let data = &body["data"];
        Ok(LookupResult {
            e164_number: data["phone_number"].as_str().unwrap_or(e164).to_string(),
            country_code: data["country_code"].as_str().unwrap_or("UNKNOWN").to_string(),
            carrier_name: data["carrier"]["name"].as_str().unwrap_or("unknown").to_string(),
            line_type: data["carrier"]["type"].as_str().unwrap_or("unknown").to_string(),
            is_valid: data["valid_number"].as_bool().unwrap_or(true),
            risk_level: "live_verified".into(),
            source_mode: if self.allow_base_override && base != "https://api.telnyx.com" {
                "contract_test".into()
            } else {
                "live_carrier".into()
            },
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

pub mod mock;
pub mod providers;

use async_trait::async_trait;
use calvik_core::error::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OutboundMessageRequest {
    pub channel: String,
    pub from_addr: String,
    pub to_addr: String,
    pub body: String,
    pub segments: i32,
    #[serde(default)]
    pub template_name: Option<String>,
    #[serde(default)]
    pub template_category: Option<String>,
    #[serde(default)]
    pub template_variables: Option<Vec<String>>,
    #[serde(default)]
    pub media_url: Option<String>,
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub media_filename: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdapterDeliveryResult {
    pub adapter_name: String,
    pub delivery_mode: String, // "live_carrier" | "simulated"
    pub provider_sid: String,
    pub status: String, // "sent" | "delivered" | "read" | "failed"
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
    pub rtp_packets_received: usize,
    #[serde(skip)]
    pub captured_audio_wav: Option<Vec<u8>>,
    #[serde(skip)]
    pub rtp_socket: Option<std::sync::Arc<tokio::net::UdpSocket>>,
    #[serde(skip)]
    pub initial_pcm_samples: Vec<i16>,
    pub local_rtp_port: Option<u16>,
    pub remote_rtp_addr: Option<String>,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub provider: String,
    pub channels: Vec<String>,
    pub supports_templates: bool,
    pub supports_media: bool,
    pub supports_inbound_webhooks: bool,
    pub supports_lookup: bool,
    pub supports_sip_trunk: bool,
    pub native_signature_scheme: String,
    pub rate_limit_rps: u32,
    pub simulated: bool,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::LiveCarrierRegistry;
    use tokio::net::UdpSocket;

    #[test]
    fn mock_providers_blocked_when_disabled() {
        let reg = LiveCarrierRegistry::with_mock_enabled(false);
        assert!(reg.select_messaging(Some("mock")).is_err());
        assert!(reg.select_sip(Some("mock")).is_err());
        assert!(reg.select_lookup(Some("mock")).is_err());
    }

    #[tokio::test]
    async fn mock_messaging_handles_scenarios_and_whatsapp_templates() {
        let reg = LiveCarrierRegistry::with_mock_enabled(true);
        let msg = reg.select_messaging(Some("mock")).unwrap();

        let ok = msg
            .send_message(
                &OutboundMessageRequest {
                    channel: "sms".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    body: "Hello".into(),
                    segments: 1,
                    ..Default::default()
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(ok.delivery_mode, "simulated");
        assert_eq!(ok.status, "delivered");

        // HTTP 429 & timeout simulations
        assert!(msg
            .send_message(
                &OutboundMessageRequest {
                    channel: "sms".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    body: "[SIM_429] rate".into(),
                    segments: 1,
                    ..Default::default()
                },
                None,
            )
            .await
            .is_err());

        // WhatsApp valid template + media vs invalid template
        let wa_ok = msg
            .send_message(
                &OutboundMessageRequest {
                    channel: "whatsapp".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    body: "Welcome".into(),
                    segments: 1,
                    template_name: Some("welcome_v1".into()),
                    template_category: Some("UTILITY".into()),
                    media_type: Some("image".into()),
                    media_url: Some("https://example.com/a.png".into()),
                    ..Default::default()
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(wa_ok.status, "delivered");

        assert!(msg
            .send_message(
                &OutboundMessageRequest {
                    channel: "whatsapp".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    body: "Bad".into(),
                    segments: 1,
                    template_name: Some("invalid_tpl".into()),
                    ..Default::default()
                },
                None,
            )
            .await
            .is_err());
    }

    #[tokio::test]
    async fn mock_lookup_and_local_udp_sip_exchange() {
        let reg = LiveCarrierRegistry::with_mock_enabled(true);
        let lk = reg.select_lookup(Some("mock")).unwrap();
        let res = lk.lookup_number("+14155550199", None).await.unwrap();
        assert_eq!(res.country_code, "US");
        assert!(res.is_valid);

        let inv = lk.lookup_number("+10005550199", None).await.unwrap();
        assert!(!inv.is_valid);

        // Real local UDP SIP UAS responding 180 Ringing -> 200 OK
        let uas = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = uas.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            let (n, peer) = uas.recv_from(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            assert!(req.starts_with("INVITE sip:"));
            uas.send_to(b"SIP/2.0 180 Ringing\r\nContent-Length: 0\r\n\r\n", peer)
                .await
                .unwrap();
            uas.send_to(b"SIP/2.0 200 OK\r\nContent-Length: 0\r\n\r\n", peer)
                .await
                .unwrap();
            let (n2, _) = uas.recv_from(&mut buf).await.unwrap();
            assert!(String::from_utf8_lossy(&buf[..n2]).starts_with("ACK "));
        });

        let sip = reg.select_sip(Some("mock")).unwrap();
        let dial = sip
            .dial_sip(
                &OutboundSipDialRequest {
                    call_id: "c_udp_1".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    sip_uri: format!("sip:127.0.0.1:{}", addr.port()),
                    trunk_provider: "mock".into(),
                    livekit_room: "room_1".into(),
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(dial.sip_status, 200);
        assert!(dial.answered);
        assert_eq!(dial.delivery_mode, "simulated_sip_udp");
        assert_eq!(dial.rtp_packets_received, 0);
        assert!(dial.captured_audio_wav.is_none());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn rtp_audio_capture_decodes_real_ulaw_and_rejects_empty_stream() {
        let reg = LiveCarrierRegistry::with_mock_enabled(true);
        let uas = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let sip_addr = uas.local_addr().unwrap();
        let peer_rtp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let peer_rtp_port = peer_rtp.local_addr().unwrap().port();

        // Peer encodes a real 1000Hz tone into ITU-T G.711 PCMU (PT=0) RTP packets
        let server = tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            let (n, peer) = uas.recv_from(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let caller_rtp_port = req
                .lines()
                .find_map(|l| l.trim().strip_prefix("m=audio "))
                .and_then(|r| r.split_whitespace().next())
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap();

            let sdp = format!(
                "v=0\r\no=- 1 1 IN IP4 127.0.0.1\r\ns=TestUAS\r\nc=IN IP4 127.0.0.1\r\nt=0 0\r\nm=audio {peer_rtp_port} RTP/AVP 0\r\na=rtpmap:0 PCMU/8000\r\n"
            );
            let ok = format!("SIP/2.0 200 OK\r\nContent-Type: application/sdp\r\nContent-Length: {}\r\n\r\n{}", sdp.len(), sdp);
            uas.send_to(ok.as_bytes(), peer).await.unwrap();

            let _ = uas.recv_from(&mut buf).await.unwrap(); // ACK
            // Send 4 real PCMU 1000Hz audio RTP packets directly to caller's negotiated RTP port
            for seq in 0u16..4 {
                let mut pkt = vec![0x80u8, 0x00u8];
                pkt.extend_from_slice(&seq.to_be_bytes());
                pkt.extend_from_slice(&(seq as u32 * 160).to_be_bytes());
                pkt.extend_from_slice(&0xCAFEBABEu32.to_be_bytes());
                for i in 0..160 {
                    let s = (((seq as usize * 160 + i) as f32) * 2.0 * std::f32::consts::PI * 1000.0 / 8000.0).sin();
                    pkt.push(mock::pcm16_to_ulaw((s * 12000.0) as i16));
                }
                peer_rtp.send_to(&pkt, format!("127.0.0.1:{caller_rtp_port}")).await.unwrap();
            }
        });

        let dial = reg
            .select_sip(Some("mock"))
            .unwrap()
            .dial_sip(
                &OutboundSipDialRequest {
                    call_id: "c_rtp_cap".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    sip_uri: format!("sip:127.0.0.1:{}", sip_addr.port()),
                    trunk_provider: "mock".into(),
                    livekit_room: "room_cap".into(),
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(dial.sip_status, 200);
        assert_eq!(dial.delivery_mode, "simulated_sip_rtp_udp");
        assert!(dial.rtp_packets_received >= 4, "expected >=4 RTP packets, got {}", dial.rtp_packets_received);
        let wav = dial.captured_audio_wav.expect("expected captured PCM16 WAV from real RTP");
        assert!(wav.starts_with(b"RIFF"));
        assert_eq!(wav.len(), 44 + 4 * 160 * 2);
        // Verify captured PCM16 samples carry genuine non-zero audio energy (not zero/silence)
        let peak = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c).abs())
            .max()
            .unwrap_or(0);
        assert!(peak > 5000, "expected decoded 1000Hz PCMU energy peak > 5000, got {peak}");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn live_provider_http_contracts_via_local_server() {
        use serde_json::json;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let telnyx_hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = telnyx_hits.clone();

        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let hits = hits_clone.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 8192];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let (status, body) = if first_line.contains("POST /v2/messages") {
                        let c = hits.fetch_add(1, Ordering::SeqCst);
                        if c == 0 {
                            ("429 Too Many Requests", r#"{"errors":[{"detail":"rate limited"}]}"#.to_string())
                        } else {
                            ("200 OK", r#"{"data":{"id":"telnyx_msg_123"}}"#.to_string())
                        }
                    } else if first_line.contains("Messages.json") {
                        ("201 Created", r#"{"sid":"SM_twilio_999"}"#.to_string())
                    } else if first_line.contains("/messages") {
                        ("200 OK", r#"{"messages":[{"id":"wamid.abc123"}]}"#.to_string())
                    } else if first_line.contains("POST /v2/calls") {
                        ("200 OK", r#"{"data":{"call_control_id":"cc_telnyx_1"}}"#.to_string())
                    } else if first_line.contains("Calls.json") {
                        ("200 OK", r#"{"sid":"CA_twilio_1"}"#.to_string())
                    } else if first_line.contains("/v2/number_lookup/") {
                        ("200 OK", r#"{"data":{"phone_number":"+14155550199","country_code":"US","valid_number":true,"carrier":{"name":"Telnyx Mobile","type":"mobile"}}}"#.to_string())
                    } else if first_line.contains("/v2/PhoneNumbers/") {
                        ("200 OK", r#"{"phone_number":"+14155550199","country_code":"US","valid":true,"line_type_intelligence":{"carrier_name":"AT&T","type":"mobile"}}"#.to_string())
                    } else if first_line.contains("/v20.0/media_1") {
                        ("200 OK", format!(r#"{{"url":"http://127.0.0.1:{port}/media_bin","mime_type":"audio/ogg"}}"#))
                    } else if first_line.contains("/media_bin") {
                        ("200 OK", "RAW_MEDIA_BYTES".to_string())
                    } else {
                        ("404 Not Found", "{}".to_string())
                    };
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });

        let reg = LiveCarrierRegistry::with_mock_enabled(true);
        assert!(reg.capabilities().len() >= 4);
        let base = format!("http://127.0.0.1:{port}");

        // Telnyx SMS with automatic 429 retry
        let tx = reg.select_messaging(Some("telnyx")).unwrap();
        let res_tx = tx
            .send_message(
                &OutboundMessageRequest {
                    channel: "sms".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    body: "Contract test".into(),
                    segments: 1,
                    ..Default::default()
                },
                Some(&json!({"api_key": "k_test", "api_base_url": base})),
            )
            .await
            .unwrap();
        assert_eq!(res_tx.provider_sid, "telnyx_msg_123");
        assert_eq!(telnyx_hits.load(Ordering::SeqCst), 2);

        // Twilio SMS
        let tw = reg.select_messaging(Some("twilio")).unwrap();
        let res_tw = tw
            .send_message(
                &OutboundMessageRequest {
                    channel: "sms".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    body: "Twilio contract".into(),
                    segments: 1,
                    ..Default::default()
                },
                Some(&json!({"account_sid": "AC123", "auth_token": "tok", "api_base_url": base})),
            )
            .await
            .unwrap();
        assert_eq!(res_tw.provider_sid, "SM_twilio_999");

        // Meta WhatsApp template + media retrieval
        let wa = reg.select_messaging(Some("meta_whatsapp")).unwrap();
        let res_wa = wa
            .send_message(
                &OutboundMessageRequest {
                    channel: "whatsapp".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    body: "WA contract".into(),
                    segments: 1,
                    template_name: Some("welcome_v1".into()),
                    template_variables: Some(vec!["Alice".into()]),
                    ..Default::default()
                },
                Some(&json!({"access_token": "wa_tok", "phone_number_id": "pn_1", "api_base_url": base})),
            )
            .await
            .unwrap();
        assert_eq!(res_wa.provider_sid, "wamid.abc123");
        let (mime, bytes) = reg
            .fetch_meta_media("media_1", &json!({"access_token": "wa_tok", "api_base_url": base}))
            .await
            .unwrap();
        assert_eq!(mime, "audio/ogg");
        assert_eq!(bytes, b"RAW_MEDIA_BYTES");

        // Telnyx + Twilio SIP & Lookup
        let sip_tx = reg.select_sip(Some("telnyx")).unwrap();
        let d_tx = sip_tx
            .dial_sip(
                &OutboundSipDialRequest {
                    call_id: "c1".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    sip_uri: "sip:t".into(),
                    trunk_provider: "telnyx".into(),
                    livekit_room: "r1".into(),
                },
                Some(&json!({"api_key": "k", "connection_id": "conn_1", "api_base_url": base})),
            )
            .await
            .unwrap();
        assert_eq!(d_tx.provider_call_id, "cc_telnyx_1");

        let sip_tw = reg.select_sip(Some("twilio")).unwrap();
        let d_tw = sip_tw
            .dial_sip(
                &OutboundSipDialRequest {
                    call_id: "c2".into(),
                    from_addr: "+14155550100".into(),
                    to_addr: "+14155550199".into(),
                    sip_uri: "sip:t".into(),
                    trunk_provider: "twilio".into(),
                    livekit_room: "r2".into(),
                },
                Some(&json!({"account_sid": "AC1", "auth_token": "t", "twiml_url": "https://x.test/twiml", "api_base_url": base})),
            )
            .await
            .unwrap();
        assert_eq!(d_tw.provider_call_id, "CA_twilio_1");

        let lk_tx = reg.select_lookup(Some("telnyx")).unwrap();
        assert_eq!(
            lk_tx.lookup_number("+14155550199", Some(&json!({"api_key": "k", "api_base_url": base}))).await.unwrap().carrier_name,
            "Telnyx Mobile"
        );
        let lk_tw = reg.select_lookup(Some("twilio")).unwrap();
        assert_eq!(
            lk_tw.lookup_number("+14155550199", Some(&json!({"account_sid": "AC1", "auth_token": "t", "api_base_url": base}))).await.unwrap().carrier_name,
            "AT&T"
        );
    }
}

use crate::{
    AdapterDeliveryResult, LookupProvider, LookupResult, MessagingProvider,
    OutboundMessageRequest, OutboundSipDialRequest, SipDialResult, SipTrunkProvider,
};
use async_trait::async_trait;
use calvik_core::error::{CalvikError, Result};
use serde_json::{json, Value};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use uuid::Uuid;

const KNOWN_WA_TEMPLATES: &[&str] = &[
    "welcome_v1",
    "otp_code",
    "order_update",
    "appointment_reminder",
    "support_followup",
];
const VALID_WA_CATEGORIES: &[&str] = &["UTILITY", "AUTHENTICATION", "MARKETING"];
const VALID_MEDIA_TYPES: &[&str] = &["image", "document", "video", "audio"];

pub struct MockMessagingProvider;

#[async_trait]
impl MessagingProvider for MockMessagingProvider {
    fn name(&self) -> &'static str {
        "mock"
    }

    async fn send_message(
        &self,
        req: &OutboundMessageRequest,
        creds: Option<&Value>,
    ) -> Result<AdapterDeliveryResult> {
        let scenario = detect_msg_scenario(req, creds);

        let delay_ms = creds
            .and_then(|c| c.get("delay_ms"))
            .and_then(|v| v.as_u64())
            .or_else(|| parse_delay_directive(&req.body))
            .unwrap_or(0)
            .min(5_000);
        if delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        }

        // WhatsApp template & media validation
        if req.channel == "whatsapp" {
            if let Some(ref tpl) = req.template_name {
                let t = tpl.trim();
                if t.is_empty() || t.starts_with("invalid") || !KNOWN_WA_TEMPLATES.contains(&t) {
                    return Err(CalvikError::Validation(format!(
                        "invalid WhatsApp template '{t}'; allowed: {}",
                        KNOWN_WA_TEMPLATES.join(", ")
                    )));
                }
                let cat = req
                    .template_category
                    .as_deref()
                    .unwrap_or("UTILITY")
                    .to_ascii_uppercase();
                if !VALID_WA_CATEGORIES.contains(&cat.as_str()) {
                    return Err(CalvikError::Validation(format!(
                        "invalid WhatsApp template_category '{cat}'; allowed: UTILITY, AUTHENTICATION, MARKETING"
                    )));
                }
            }
            if let Some(ref mt) = req.media_type {
                let m = mt.to_ascii_lowercase();
                if !VALID_MEDIA_TYPES.contains(&m.as_str()) {
                    return Err(CalvikError::Validation(format!(
                        "unsupported WhatsApp media_type '{mt}'"
                    )));
                }
                if req.media_url.as_deref().unwrap_or("").trim().is_empty() {
                    return Err(CalvikError::Validation(
                        "media_url is required when media_type is specified".into(),
                    ));
                }
            }
        }

        match scenario.as_str() {
            "timeout" => Err(CalvikError::Provider(
                "mock provider HTTP timeout after 12000ms".into(),
            )),
            "disconnect" => Err(CalvikError::Provider(
                "mock provider connection reset by peer".into(),
            )),
            "http_400" | "invalid_number" => Err(CalvikError::Provider(
                "mock provider HTTP 400: invalid destination number".into(),
            )),
            "http_429" => Err(CalvikError::Provider(
                "mock provider HTTP 429: carrier rate limit exceeded".into(),
            )),
            "http_500" => Err(CalvikError::Provider(
                "mock provider HTTP 500: upstream gateway error".into(),
            )),
            "fail" => Ok(AdapterDeliveryResult {
                adapter_name: "mock".into(),
                delivery_mode: "simulated".into(),
                provider_sid: format!("MOCK_FAIL_{}", Uuid::new_v4().simple()),
                status: "failed".into(),
                carrier_cost_micros: 0,
                raw_response: json!({
                    "simulated": true,
                    "notice": "SIMULATED — NO REAL SMS OR WHATSAPP SENT",
                    "status": "failed",
                    "error": "simulated handset delivery failure"
                }),
            }),
            _ => {
                let status = creds
                    .and_then(|c| c.get("delivery_status"))
                    .and_then(|v| v.as_str())
                    .filter(|s| matches!(*s, "sent" | "delivered" | "read"))
                    .unwrap_or("delivered")
                    .to_string();
                let unit_cost = if req.channel == "whatsapp" { 5000 } else { 4000 };
                Ok(AdapterDeliveryResult {
                    adapter_name: "mock".into(),
                    delivery_mode: "simulated".into(),
                    provider_sid: format!("MOCK_{}", &Uuid::new_v4().simple().to_string()[..12]),
                    status: status.clone(),
                    carrier_cost_micros: unit_cost * (req.segments.max(1) as i64),
                    raw_response: json!({
                        "simulated": true,
                        "notice": if req.channel == "whatsapp" {
                            "SIMULATED — NO REAL WHATSAPP MESSAGE SENT"
                        } else {
                            "SIMULATED — NO REAL SMS SENT"
                        },
                        "channel": req.channel,
                        "to": req.to_addr,
                        "status": status,
                        "template_name": req.template_name,
                        "template_category": req.template_category,
                        "media_url": req.media_url,
                        "media_type": req.media_type
                    }),
                })
            }
        }
    }
}

fn detect_msg_scenario(req: &OutboundMessageRequest, creds: Option<&Value>) -> String {
    if req.body.contains("[SIM_TIMEOUT]") {
        return "timeout".into();
    }
    if req.body.contains("[SIM_429]") {
        return "http_429".into();
    }
    if req.body.contains("[SIM_500]") {
        return "http_500".into();
    }
    if req.body.contains("[SIM_400]") {
        return "http_400".into();
    }
    if req.body.contains("[SIM_FAIL]") || req.to_addr.ends_with("9999") {
        return "fail".into();
    }
    creds
        .and_then(|c| c.get("scenario"))
        .and_then(|v| v.as_str())
        .unwrap_or("success")
        .to_ascii_lowercase()
}

fn parse_delay_directive(body: &str) -> Option<u64> {
    let idx = body.find("[SIM_DELAY:")?;
    let rest = &body[idx + 11..];
    let end = rest.find(']')?;
    rest[..end].trim().parse::<u64>().ok()
}

pub struct MockLookupProvider;

#[async_trait]
impl LookupProvider for MockLookupProvider {
    async fn lookup_number(&self, e164: &str, creds: Option<&Value>) -> Result<LookupResult> {
        let scenario = creds
            .and_then(|c| c.get("scenario"))
            .and_then(|v| v.as_str())
            .unwrap_or("success")
            .to_ascii_lowercase();

        match scenario.as_str() {
            "timeout" => return Err(CalvikError::Provider("mock lookup timeout".into())),
            "http_500" => return Err(CalvikError::Provider("mock lookup HTTP 500".into())),
            "http_429" => return Err(CalvikError::Provider("mock lookup HTTP 429".into())),
            _ => {}
        }

        let (country, carrier, line_type, valid, risk) = enrich_from_fixture(e164);
        Ok(LookupResult {
            e164_number: e164.to_string(),
            country_code: country.into(),
            carrier_name: carrier.into(),
            line_type: line_type.into(),
            is_valid: valid,
            risk_level: risk.into(),
            source_mode: "simulated".into(),
        })
    }
}

fn enrich_from_fixture(e164: &str) -> (&'static str, &'static str, &'static str, bool, &'static str) {
    if e164.starts_with("+1000") || e164.starts_with("+1999") {
        return ("US", "Unallocated Test Range", "invalid", false, "high");
    }
    if e164.starts_with("+1800") || e164.starts_with("+1888") {
        return ("US", "Toll-Free Mock Carrier", "toll_free", true, "low");
    }
    if e164.starts_with("+1415") || e164.starts_with("+1212") || e164.starts_with("+1") {
        return ("US", "Calvik Simulated Wireless US", "mobile", true, "low");
    }
    if e164.starts_with("+447") {
        return ("GB", "Calvik Simulated Mobile UK", "mobile", true, "low");
    }
    if e164.starts_with("+44") {
        return ("GB", "Calvik Simulated Fixed UK", "landline", true, "low");
    }
    if e164.starts_with("+91") {
        return ("IN", "Calvik Simulated Telecom IN", "mobile", true, "low");
    }
    if e164.starts_with("+49") {
        return ("DE", "Calvik Simulated Mobile DE", "mobile", true, "low");
    }
    ("ZZ", "Simulated International Carrier", "voip", true, "medium")
}

pub struct MockSipTrunkProvider;

#[async_trait]
impl SipTrunkProvider for MockSipTrunkProvider {
    fn name(&self) -> &'static str {
        "mock"
    }

    async fn dial_sip(
        &self,
        req: &OutboundSipDialRequest,
        creds: Option<&Value>,
    ) -> Result<SipDialResult> {
        let start = Instant::now();

        // Real local UDP SIP UAS exchange when pointing to localhost/127.0.0.1
        if let Some(target) = parse_local_udp_sip_target(&req.sip_uri) {
            return dial_local_udp_sip(req, &target, start).await;
        }

        let delay_ms = creds
            .and_then(|c| c.get("delay_ms"))
            .and_then(|v| v.as_u64())
            .unwrap_or(15)
            .min(5_000);
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;

        let scenario = if req.sip_uri.contains("fail503") || req.to_addr.ends_with("0503") {
            "sip_503"
        } else if req.to_addr.ends_with("0486") {
            "busy"
        } else if req.to_addr.ends_with("0480") {
            "no_answer"
        } else if req.to_addr.ends_with("0404") {
            "invalid"
        } else if req.to_addr.ends_with("0408") {
            "timeout"
        } else {
            creds
                .and_then(|c| c.get("scenario"))
                .and_then(|v| v.as_str())
                .unwrap_or("answer")
        };

        let latency = start.elapsed().as_millis() as i32;
        match scenario {
            "disconnect" => Err(CalvikError::Provider("simulated SIP trunk disconnect".into())),
            "sip_503" => Ok(sim_sip_result(503, "34 No circuit/channel available (SIMULATED)", String::new(), false, latency)),
            "timeout" => Ok(sim_sip_result(408, "102 Recovery on timer expiry (SIMULATED)", String::new(), false, latency)),
            "busy" => Ok(sim_sip_result(486, "17 User busy (SIMULATED)", String::new(), false, latency)),
            "no_answer" => Ok(sim_sip_result(480, "19 No answer from user (SIMULATED)", String::new(), false, latency)),
            "invalid" => Ok(sim_sip_result(404, "1 Unallocated number (SIMULATED)", String::new(), false, latency)),
            _ => Ok(sim_sip_result(
                200,
                "16 Normal clearing / SIMULATED — NO REAL TELEPHONE CALL MADE",
                format!("mock_sip_{}", &Uuid::new_v4().simple().to_string()[..12]),
                true,
                latency,
            )),
        }
    }
}

fn sim_sip_result(
    sip_status: u16,
    q850_cause: &str,
    provider_call_id: String,
    answered: bool,
    setup_latency_ms: i32,
) -> SipDialResult {
    SipDialResult {
        sip_status,
        q850_cause: q850_cause.into(),
        provider_call_id,
        answered,
        setup_latency_ms,
        delivery_mode: "simulated".into(),
        rtp_packets_received: 0,
        captured_audio_wav: None,
        rtp_socket: None,
        initial_pcm_samples: Vec::new(),
        local_rtp_port: None,
        remote_rtp_addr: None,
    }
}

fn parse_local_udp_sip_target(sip_uri: &str) -> Option<String> {
    let trimmed = sip_uri.trim().strip_prefix("sip:")?;
    let host_port = trimmed.split(';').next()?.split('@').next_back()?;
    let (host, port_str) = host_port.rsplit_once(':')?;
    if port_str.parse::<u16>().is_err() {
        return None;
    }
    if host == "127.0.0.1" || host == "localhost" {
        return Some(format!("127.0.0.1:{port_str}"));
    }
    if let Ok(std::net::IpAddr::V4(v4)) = host.parse::<std::net::IpAddr>() {
        if v4.is_loopback() || v4.is_private() {
            return Some(format!("{v4}:{port_str}"));
        }
    }
    None
}

async fn resolve_outbound_ip(target: &str) -> IpAddr {
    if let Ok(probe) = UdpSocket::bind("0.0.0.0:0").await {
        if probe.connect(target).await.is_ok() {
            if let Ok(addr) = probe.local_addr() {
                return addr.ip();
            }
        }
    }
    IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
}

/// Decodes a single RTP v2 audio packet (PT=0 PCMU or PT=8 PCMA) into linear PCM16 samples.
pub fn decode_rtp_audio_payload(pkt: &[u8], out_pcm: &mut Vec<i16>) -> bool {
    if pkt.len() <= 12 || (pkt[0] >> 6) != 2 {
        return false;
    }
    let csrc_len = ((pkt[0] & 0x0f) as usize) * 4;
    let pt = pkt[1] & 0x7f;
    let mut hdr_len = 12 + csrc_len;
    if (pkt[0] & 0x10) != 0 && pkt.len() >= hdr_len + 4 {
        let ext_words = u16::from_be_bytes([pkt[hdr_len + 2], pkt[hdr_len + 3]]) as usize;
        hdr_len += 4 + ext_words * 4;
    }
    if pkt.len() <= hdr_len || (pt != 0 && pt != 8) {
        return false;
    }
    for &b in &pkt[hdr_len..] {
        let sample = if pt == 8 { alaw_to_pcm16(b) } else { ulaw_to_pcm16(b) };
        out_pcm.push(sample);
    }
    true
}

async fn dial_local_udp_sip(
    req: &OutboundSipDialRequest,
    target: &str,
    start: Instant,
) -> Result<SipDialResult> {
    let outbound_ip = resolve_outbound_ip(target).await;
    let bind_sip = format!("{outbound_ip}:0");
    let sock = UdpSocket::bind(&bind_sip)
        .await
        .map_err(|e| CalvikError::Provider(format!("local SIP socket bind: {e}")))?;
    let rtp_sock = Arc::new(
        UdpSocket::bind("0.0.0.0:0")
            .await
            .map_err(|e| CalvikError::Provider(format!("local RTP socket bind: {e}")))?,
    );
    let local_addr = sock
        .local_addr()
        .map_err(|e| CalvikError::Provider(format!("local SIP addr: {e}")))?;
    let local_rtp_port = rtp_sock
        .local_addr()
        .map_err(|e| CalvikError::Provider(format!("local RTP addr: {e}")))?
        .port();

    let call_id = format!("{}@{}", req.call_id, outbound_ip);
    let branch = format!("z9hG4bK{}", &Uuid::new_v4().simple().to_string()[..12]);
    let sdp = format!(
        "v=0\r\n\
         o=calvik 1 1 IN IP4 {outbound_ip}\r\n\
         s=Calvik Local SIP Media\r\n\
         c=IN IP4 {outbound_ip}\r\n\
         t=0 0\r\n\
         m=audio {local_rtp_port} RTP/AVP 0 8 101\r\n\
         a=rtpmap:0 PCMU/8000\r\n\
         a=rtpmap:8 PCMA/8000\r\n\
         a=rtpmap:101 telephone-event/8000\r\n\
         a=sendrecv\r\n"
    );
    let invite = format!(
        "INVITE sip:{}@{} SIP/2.0\r\n\
         Via: SIP/2.0/UDP {};branch={}\r\n\
         From: <sip:{}@{}>;tag=calvik1\r\n\
         To: <sip:{}@{}>\r\n\
         Call-ID: {}\r\n\
         CSeq: 1 INVITE\r\n\
         Contact: <sip:calvik@{}>\r\n\
         Content-Type: application/sdp\r\n\
         Content-Length: {}\r\n\r\n{}",
        req.to_addr,
        target,
        local_addr,
        branch,
        req.from_addr,
        outbound_ip,
        req.to_addr,
        target,
        call_id,
        local_addr,
        sdp.len(),
        sdp
    );
    sock.send_to(invite.as_bytes(), target)
        .await
        .map_err(|e| CalvikError::Provider(format!("local SIP INVITE send failed: {e}")))?;

    let mut buf = [0u8; 4096];
    let mut final_code: u16 = 408;
    let mut remote_rtp_port: Option<u16> = None;
    let mut remote_rtp_ip = "127.0.0.1".to_string();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            break;
        }
        match tokio::time::timeout(deadline - now, sock.recv_from(&mut buf)).await {
            Ok(Ok((n, _))) => {
                let text = String::from_utf8_lossy(&buf[..n]);
                if let Some(code) = parse_sip_status_line(&text) {
                    if code < 200 {
                        continue; // provisional 100/180/183
                    }
                    final_code = code;
                    if code == 200 {
                        remote_rtp_port = parse_sdp_audio_port(&text);
                        if let Some(ip) = parse_sdp_connection_ip(&text) {
                            remote_rtp_ip = ip;
                        }
                        let to_tag = parse_sip_to_tag(&text).unwrap_or_else(|| "uas1".into());
                        let ack = format!(
                            "ACK sip:{}@{} SIP/2.0\r\n\
                             Via: SIP/2.0/UDP {};branch={}\r\n\
                             From: <sip:{}@{}>;tag=calvik1\r\n\
                             To: <sip:{}@{}>;tag={}\r\n\
                             Call-ID: {}\r\n\
                             CSeq: 1 ACK\r\n\
                             Content-Length: 0\r\n\r\n",
                            req.to_addr, target, local_addr, branch, req.from_addr, outbound_ip, req.to_addr, target, to_tag, call_id
                        );
                        let _ = sock.send_to(ack.as_bytes(), target).await;
                    }
                    break;
                }
            }
            _ => break,
        }
    }

    // If remote SDP included an audio RTP port, transmit PCMU speech-band packets and capture incoming RTP audio
    let mut rtp_rx_count = 0usize;
    let mut captured_pcm: Vec<i16> = Vec::new();
    let remote_rtp_addr = remote_rtp_port.map(|rport| format!("{remote_rtp_ip}:{rport}"));
    if final_code == 200 {
        if let Some(ref rtp_target) = remote_rtp_addr {
            for seq in 0u16..5 {
                let mut pkt = vec![0x80u8, 0x00u8]; // RTP v2, PT=0 (PCMU)
                pkt.extend_from_slice(&seq.to_be_bytes());
                pkt.extend_from_slice(&(seq as u32 * 160).to_be_bytes());
                pkt.extend_from_slice(&0x12345678u32.to_be_bytes()); // SSRC
                for i in 0..160 {
                    let s = (((seq as usize * 160 + i) as f32) * 2.0 * std::f32::consts::PI * 600.0 / 8000.0).sin();
                    pkt.push(pcm16_to_ulaw((s * 8000.0) as i16));
                }
                let _ = rtp_sock.send_to(&pkt, rtp_target).await;
            }
            let rtp_deadline = tokio::time::Instant::now() + Duration::from_millis(300);
            let mut rbuf = [0u8; 2048];
            while tokio::time::Instant::now() < rtp_deadline {
                let rem = rtp_deadline.saturating_duration_since(tokio::time::Instant::now());
                match tokio::time::timeout(rem.min(Duration::from_millis(80)), rtp_sock.recv_from(&mut rbuf)).await {
                    Ok(Ok((rn, _))) => {
                        if decode_rtp_audio_payload(&rbuf[..rn], &mut captured_pcm) {
                            rtp_rx_count += 1;
                        }
                    }
                    _ => break,
                }
            }
        }
    }

    let captured_audio_wav = if rtp_rx_count > 0 && !captured_pcm.is_empty() {
        Some(encode_pcm16_wav_8k(&captured_pcm))
    } else {
        None
    };

    let latency = start.elapsed().as_millis() as i32;
    let cause = if rtp_rx_count > 0 {
        format!(
            "Local UDP SIP {final_code} + Bidirectional RTP ({rtp_rx_count} pkts, {} samples captured)",
            captured_pcm.len()
        )
    } else {
        format!("Local UDP SIP {final_code}")
    };
    let answered = final_code == 200;
    Ok(SipDialResult {
        sip_status: final_code,
        q850_cause: cause,
        provider_call_id: call_id,
        answered,
        setup_latency_ms: latency,
        rtp_packets_received: rtp_rx_count,
        captured_audio_wav,
        rtp_socket: if answered { Some(rtp_sock) } else { None },
        initial_pcm_samples: captured_pcm,
        local_rtp_port: if answered { Some(local_rtp_port) } else { None },
        remote_rtp_addr,
        delivery_mode: if rtp_rx_count > 0 {
            "simulated_sip_rtp_udp".into()
        } else {
            "simulated_sip_udp".into()
        },
    })
}

fn parse_sip_to_tag(sip_msg: &str) -> Option<String> {
    for line in sip_msg.lines() {
        let lower = line.trim().to_ascii_lowercase();
        if lower.starts_with("to:") {
            if let Some(idx) = lower.find("tag=") {
                let raw = &line.trim()[idx + 4..];
                let tag = raw.split(';').next()?.trim();
                if !tag.is_empty() {
                    return Some(tag.to_string());
                }
            }
        }
    }
    None
}

pub fn ulaw_to_pcm16(u_val: u8) -> i16 {
    let u = !u_val;
    let sign = (u & 0x80) != 0;
    let exponent = ((u >> 4) & 0x07) as i32;
    let mantissa = (u & 0x0f) as i32;
    let sample = ((mantissa << 3) + 0x84) << exponent;
    let linear = sample - 0x84;
    if sign { -(linear as i16) } else { linear as i16 }
}

pub fn alaw_to_pcm16(a_val: u8) -> i16 {
    let a = a_val ^ 0x55;
    let sign = (a & 0x80) == 0;
    let seg = ((a >> 4) & 0x07) as i32;
    let mut t = ((a & 0x0f) as i32) << 4;
    match seg {
        0 => t += 8,
        1 => t += 0x108,
        _ => {
            t += 0x108;
            t <<= seg - 1;
        }
    }
    if sign { -(t as i16) } else { t as i16 }
}

pub fn pcm16_to_ulaw(sample: i16) -> u8 {
    const BIAS: i32 = 0x84;
    const CLIP: i32 = 32635;
    let mut s = sample as i32;
    let sign = if s < 0 {
        s = -s;
        0x80
    } else {
        0x00
    };
    if s > CLIP {
        s = CLIP;
    }
    s += BIAS;
    let mut exponent = 7i32;
    let mut exp_mask = 0x4000;
    while (s & exp_mask) == 0 && exponent > 0 {
        exponent -= 1;
        exp_mask >>= 1;
    }
    let mantissa = (s >> (exponent + 3)) & 0x0f;
    !(sign | (exponent << 4) | mantissa) as u8
}

pub fn encode_pcm16_wav_8k(pcm: &[i16]) -> Vec<u8> {
    let sample_rate: u32 = 8000;
    let data_size = (pcm.len() * 2) as u32;
    let riff_size = 36 + data_size;
    let mut wav = Vec::with_capacity(44 + data_size as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());
    for &s in pcm {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

fn parse_sdp_connection_ip(sip_msg: &str) -> Option<String> {
    for line in sip_msg.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("c=IN IP4 ") {
            let ip = rest.split_whitespace().next()?.trim();
            if !ip.is_empty() && ip != "0.0.0.0" {
                return Some(ip.to_string());
            }
        }
    }
    None
}

fn parse_sdp_audio_port(sip_msg: &str) -> Option<u16> {
    for line in sip_msg.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("m=audio ") {
            return rest.split_whitespace().next()?.parse::<u16>().ok();
        }
    }
    None
}

fn parse_sip_status_line(msg: &str) -> Option<u16> {
    let first = msg.lines().next()?;
    let mut parts = first.split_whitespace();
    let proto = parts.next()?;
    if !proto.starts_with("SIP/2.0") {
        return None;
    }
    parts.next()?.parse::<u16>().ok()
}

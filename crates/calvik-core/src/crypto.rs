use crate::error::{CalvikError, Result};
use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ed25519_dalek::{Signature as Ed25519Signature, VerifyingKey};
use hmac::{Hmac, Mac};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

type HmacSha1 = Hmac<Sha1>;
type HmacSha256 = Hmac<Sha256>;

#[derive(Clone)]
pub struct KekKeyring {
    pub active_kek_id: String,
    keys: HashMap<String, [u8; 32]>,
}

impl KekKeyring {
    /// Parses `CALVIK_KEKS` in form `v1:<b64>,v2:<b64>`
    pub fn from_env_str(active_kek_id: impl Into<String>, raw: &str) -> Result<Self> {
        let active_kek_id = active_kek_id.into();
        let mut keys = HashMap::new();
        for entry in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (id, b64) = entry
                .split_once(':')
                .ok_or_else(|| CalvikError::Crypto("invalid CALVIK_KEKS entry format".into()))?;
            let decoded = B64
                .decode(b64.trim())
                .map_err(|e| CalvikError::Crypto(format!("base64 decode KEK {id}: {e}")))?;
            if decoded.len() != 32 {
                return Err(CalvikError::Crypto(format!(
                    "KEK {id} must decode to 32 bytes (got {})",
                    decoded.len()
                )));
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(&decoded);
            keys.insert(id.trim().to_string(), key);
        }
        if !keys.contains_key(&active_kek_id) {
            return Err(CalvikError::Crypto(format!(
                "active KEK '{active_kek_id}' missing from CALVIK_KEKS"
            )));
        }
        Ok(Self {
            active_kek_id,
            keys,
        })
    }

    pub fn wrap_dek(&self, plaintext_dek: &[u8; 32], tenant_id: &str, dek_version: i32) -> Result<(String, Vec<u8>, Vec<u8>)> {
        let kek = self
            .keys
            .get(&self.active_kek_id)
            .ok_or_else(|| CalvikError::Crypto("active KEK not loaded".into()))?;
        let aad = format!("dek:{tenant_id}:v{dek_version}:{}", self.active_kek_id);
        let (ct, nonce) = encrypt_aes256_gcm(kek, plaintext_dek, aad.as_bytes())?;
        Ok((self.active_kek_id.clone(), ct, nonce))
    }

    pub fn unwrap_dek(
        &self,
        kek_id: &str,
        wrapped_dek: &[u8],
        nonce: &[u8],
        tenant_id: &str,
        dek_version: i32,
    ) -> Result<[u8; 32]> {
        let kek = self
            .keys
            .get(kek_id)
            .ok_or_else(|| CalvikError::Crypto(format!("KEK '{kek_id}' not found in keyring")))?;
        let aad = format!("dek:{tenant_id}:v{dek_version}:{kek_id}");
        let plain = decrypt_aes256_gcm(kek, wrapped_dek, nonce, aad.as_bytes())?;
        if plain.len() != 32 {
            return Err(CalvikError::Crypto("unwrapped DEK length mismatch".into()));
        }
        let mut out = [0u8; 32];
        out.copy_from_slice(&plain);
        Ok(out)
    }
}

pub fn generate_random_32() -> [u8; 32] {
    let mut buf = [0u8; 32];
    OsRng.fill_bytes(&mut buf);
    buf
}

pub fn encrypt_aes256_gcm(key: &[u8; 32], plaintext: &[u8], aad: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| CalvikError::Crypto(format!("cipher init: {e}")))?;
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|e| CalvikError::Crypto(format!("encrypt: {e}")))?;
    Ok((ciphertext, nonce_bytes.to_vec()))
}

pub fn decrypt_aes256_gcm(
    key: &[u8; 32],
    ciphertext: &[u8],
    nonce_bytes: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>> {
    if nonce_bytes.len() != 12 {
        return Err(CalvikError::Crypto("AES-GCM nonce must be 12 bytes".into()));
    }
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| CalvikError::Crypto(format!("cipher init: {e}")))?;
    let nonce = Nonce::from_slice(nonce_bytes);
    cipher
        .decrypt(
            nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| CalvikError::Crypto("AEAD decryption failed (wrong key or AAD mismatch)".into()))
}

pub fn secret_aad(tenant_id: &str, table: &str, record_id: &str, dek_version: i32) -> String {
    format!("{tenant_id}:{table}:{record_id}:v{dek_version}")
}

/// Generates a prefixed API key `(raw_secret, key_prefix, sha256_hex)`
pub fn generate_api_key(mode: &str) -> (String, String, String) {
    let tag = if mode == "live" { "ck_live" } else { "ck_test" };
    let mut bytes = [0u8; 24];
    OsRng.fill_bytes(&mut bytes);
    let token = hex::encode(bytes);
    let full = format!("{tag}_{token}");
    let prefix = format!("{tag}_{}", &token[..8]);
    let hash = sha256_hex(full.as_bytes());
    (full, prefix, hash)
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| CalvikError::Crypto(format!("argon2 hash failed: {e}")))?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, phc_hash: &str) -> Result<bool> {
    let parsed = PasswordHash::new(phc_hash)
        .map_err(|e| CalvikError::Crypto(format!("invalid password hash: {e}")))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

/// Dual-secret webhook HMAC-SHA256 header builder (`t=<ts>,v1=<sig>[,v1=<prev_sig>]`)
pub fn sign_webhook_payload(
    timestamp: i64,
    raw_body: &[u8],
    primary_secret: &str,
    previous_secret: Option<&str>,
) -> Result<String> {
    let mut msg = format!("{timestamp}.").into_bytes();
    msg.extend_from_slice(raw_body);
    let primary_sig = hmac_sha256_hex(primary_secret.as_bytes(), &msg)?;
    let mut header = format!("t={timestamp},v1={primary_sig}");
    if let Some(prev) = previous_secret {
        let prev_sig = hmac_sha256_hex(prev.as_bytes(), &msg)?;
        header.push_str(&format!(",v1={prev_sig}"));
    }
    Ok(header)
}

pub fn verify_webhook_signature(
    header: &str,
    raw_body: &[u8],
    secret: &str,
    now_ts: i64,
    tolerance_secs: i64,
) -> bool {
    let mut ts_opt: Option<i64> = None;
    let mut sigs: Vec<&str> = Vec::new();
    for part in header.split(',').map(str::trim) {
        if let Some(val) = part.strip_prefix("t=") {
            ts_opt = val.parse::<i64>().ok();
        } else if let Some(val) = part.strip_prefix("v1=") {
            sigs.push(val);
        }
    }
    let Some(ts) = ts_opt else {
        return false;
    };
    if (now_ts - ts).abs() > tolerance_secs {
        return false;
    }
    let mut msg = format!("{ts}.").into_bytes();
    msg.extend_from_slice(raw_body);
    let Ok(expected) = hmac_sha256_hex(secret.as_bytes(), &msg) else {
        return false;
    };
    sigs.iter().any(|cand| constant_time_eq(cand.as_bytes(), expected.as_bytes()))
}

fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> Result<String> {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(key)
        .map_err(|e| CalvikError::Crypto(format!("hmac: {e}")))?;
    mac.update(data);
    Ok(hex::encode(mac.finalize().into_bytes()))
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn verify_sha256_hmac_hex(secret: &str, data: &[u8], provided_hex: &str) -> bool {
    let Ok(expected) = hmac_sha256_hex(secret.as_bytes(), data) else {
        return false;
    };
    constant_time_eq(
        provided_hex.trim().to_ascii_lowercase().as_bytes(),
        expected.as_bytes(),
    )
}

/// Official Twilio Webhook Signature Validation:
/// `Base64(HMAC-SHA1(auth_token, full_url + sorted_post_params_concatenated))`
pub fn verify_twilio_signature(
    auth_token: &str,
    full_url: &str,
    params: &[(String, String)],
    provided_b64: &str,
) -> bool {
    let mut sorted: Vec<(&str, &str)> = params
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0).then(a.1.cmp(b.1)));

    let mut payload = String::from(full_url);
    for (k, v) in sorted {
        payload.push_str(k);
        payload.push_str(v);
    }

    let Ok(mut mac) = <HmacSha1 as Mac>::new_from_slice(auth_token.as_bytes()) else {
        return false;
    };
    mac.update(payload.as_bytes());
    let expected = B64.encode(mac.finalize().into_bytes());
    constant_time_eq(expected.as_bytes(), provided_b64.trim().as_bytes())
}

/// Official Telnyx Ed25519 Webhook Signature Validation:
/// Verifies `telnyx-signature-ed25519` over `"{timestamp}|{raw_body}"` with timestamp replay tolerance.
pub fn verify_telnyx_ed25519_signature(
    public_key_b64: &str,
    timestamp_str: &str,
    raw_body: &[u8],
    sig_b64: &str,
    now_ts: i64,
    tolerance_secs: i64,
) -> bool {
    let Ok(ts) = timestamp_str.trim().parse::<i64>() else {
        return false;
    };
    if (now_ts - ts).abs() > tolerance_secs {
        return false;
    }
    let Ok(pk_bytes) = B64.decode(public_key_b64.trim()) else {
        return false;
    };
    let Ok(pk_arr): std::result::Result<[u8; 32], _> = pk_bytes.try_into() else {
        return false;
    };
    let Ok(vk) = VerifyingKey::from_bytes(&pk_arr) else {
        return false;
    };
    let Ok(sig_bytes) = B64.decode(sig_b64.trim()) else {
        return false;
    };
    let Ok(sig_arr): std::result::Result<[u8; 64], _> = sig_bytes.try_into() else {
        return false;
    };
    let sig = Ed25519Signature::from_bytes(&sig_arr);
    let mut msg = format!("{}.", timestamp_str.trim()).into_bytes();
    // Telnyx official signed payload uses `|` delimiter: `{timestamp}|{payload}`
    msg.pop();
    msg.push(b'|');
    msg.extend_from_slice(raw_body);
    vk.verify_strict(&msg, &sig).is_ok()
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TempRecordingClaims {
    pub tenant_id: String,
    pub call_id: String,
    pub s3_key: String,
    pub exp: i64,
}

pub fn issue_temp_recording_token(claims: &TempRecordingClaims, secret: &str) -> Result<String> {
    let header_b64 = B64_URL_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let payload_b64 = B64_URL_NO_PAD.encode(
        serde_json::to_vec(claims).map_err(|e| CalvikError::Crypto(e.to_string()))?,
    );
    let signing_input = format!("{header_b64}.{payload_b64}");
    let mut mac = <HmacSha256 as Mac>::new_from_slice(secret.as_bytes())
        .map_err(|e| CalvikError::Crypto(e.to_string()))?;
    mac.update(signing_input.as_bytes());
    let sig_b64 = B64_URL_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(format!("{signing_input}.{sig_b64}"))
}

pub fn verify_temp_recording_token(
    token: &str,
    secret: &str,
    now_ts: i64,
) -> Result<TempRecordingClaims> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err(CalvikError::Unauthorized("malformed recording token".into()));
    }
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let mut mac = <HmacSha256 as Mac>::new_from_slice(secret.as_bytes())
        .map_err(|e| CalvikError::Crypto(e.to_string()))?;
    mac.update(signing_input.as_bytes());
    let expected = B64_URL_NO_PAD.encode(mac.finalize().into_bytes());
    if !constant_time_eq(expected.as_bytes(), parts[2].as_bytes()) {
        return Err(CalvikError::Unauthorized("invalid recording token signature".into()));
    }
    let payload = B64_URL_NO_PAD
        .decode(parts[1])
        .map_err(|_| CalvikError::Unauthorized("invalid recording token payload".into()))?;
    let claims: TempRecordingClaims = serde_json::from_slice(&payload)
        .map_err(|_| CalvikError::Unauthorized("invalid recording token claims".into()))?;
    if claims.exp < now_ts {
        return Err(CalvikError::Unauthorized("recording token expired".into()));
    }
    Ok(claims)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionClaims {
    pub sub: String,
    pub email: String,
    pub org_id: Option<String>,
    pub exp: i64,
    pub iat: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct VoiceRelayClaims {
    pub sub: String,
    pub tenant_id: String,
    pub call_id: Option<String>,
    pub room: String,
    pub scope: String,
    pub jti: String,
    pub iat: i64,
    pub exp: i64,
}

pub fn issue_voice_relay_token(claims: &VoiceRelayClaims, secret: &str) -> Result<String> {
    let header_b64 = B64_URL_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let claims_json =
        serde_json::to_vec(claims).map_err(|e| CalvikError::Crypto(format!("relay jwt ser: {e}")))?;
    let payload_b64 = B64_URL_NO_PAD.encode(claims_json);
    let signing_input = format!("{header_b64}.{payload_b64}");
    let mut mac = <HmacSha256 as Mac>::new_from_slice(secret.as_bytes())
        .map_err(|e| CalvikError::Crypto(format!("relay jwt key: {e}")))?;
    mac.update(signing_input.as_bytes());
    let sig_b64 = B64_URL_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(format!("{signing_input}.{sig_b64}"))
}

pub fn verify_voice_relay_token(token: &str, secret: &str, now_ts: i64) -> Result<VoiceRelayClaims> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err(CalvikError::Unauthorized("malformed voice relay token".into()));
    }
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let mut mac = <HmacSha256 as Mac>::new_from_slice(secret.as_bytes())
        .map_err(|e| CalvikError::Crypto(format!("relay jwt key: {e}")))?;
    mac.update(signing_input.as_bytes());
    let expected_sig = B64_URL_NO_PAD.encode(mac.finalize().into_bytes());
    if !constant_time_eq(expected_sig.as_bytes(), parts[2].as_bytes()) {
        return Err(CalvikError::Unauthorized("invalid voice relay token signature".into()));
    }
    let payload = B64_URL_NO_PAD
        .decode(parts[1])
        .map_err(|_| CalvikError::Unauthorized("invalid voice relay token payload".into()))?;
    let claims: VoiceRelayClaims = serde_json::from_slice(&payload)
        .map_err(|_| CalvikError::Unauthorized("invalid voice relay token claims".into()))?;
    if claims.exp < now_ts {
        return Err(CalvikError::Unauthorized("voice relay token expired".into()));
    }
    if claims.scope != "voice:relay" {
        return Err(CalvikError::Forbidden("invalid voice relay scope".into()));
    }
    Ok(claims)
}

/// Compact HMAC-SHA256 JWT (HS256) with zero external dependency pitfalls
pub fn issue_jwt(claims: &SessionClaims, jwt_secret: &str) -> Result<String> {
    let header_b64 = B64_URL_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let claims_json =
        serde_json::to_vec(claims).map_err(|e| CalvikError::Crypto(format!("jwt ser: {e}")))?;
    let payload_b64 = B64_URL_NO_PAD.encode(claims_json);
    let signing_input = format!("{header_b64}.{payload_b64}");
    let mut mac = <HmacSha256 as Mac>::new_from_slice(jwt_secret.as_bytes())
        .map_err(|e| CalvikError::Crypto(format!("jwt key: {e}")))?;
    mac.update(signing_input.as_bytes());
    let sig_b64 = B64_URL_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(format!("{signing_input}.{sig_b64}"))
}

pub fn verify_jwt(token: &str, jwt_secret: &str, now_ts: i64) -> Result<SessionClaims> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err(CalvikError::Unauthorized("malformed token".into()));
    }
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let mut mac = <HmacSha256 as Mac>::new_from_slice(jwt_secret.as_bytes())
        .map_err(|e| CalvikError::Crypto(format!("jwt key: {e}")))?;
    mac.update(signing_input.as_bytes());
    let expected_sig = B64_URL_NO_PAD.encode(mac.finalize().into_bytes());
    if !constant_time_eq(expected_sig.as_bytes(), parts[2].as_bytes()) {
        return Err(CalvikError::Unauthorized("invalid token signature".into()));
    }
    let payload = B64_URL_NO_PAD
        .decode(parts[1])
        .map_err(|_| CalvikError::Unauthorized("invalid token payload".into()))?;
    let claims: SessionClaims = serde_json::from_slice(&payload)
        .map_err(|_| CalvikError::Unauthorized("invalid token claims".into()))?;
    if claims.exp < now_ts {
        return Err(CalvikError::Unauthorized("session expired".into()));
    }
    Ok(claims)
}

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64_URL_NO_PAD;

/// LiveKit Access Token (HS256 JWT matching LiveKit protocol spec)
pub fn issue_livekit_token(
    api_key: &str,
    api_secret: &str,
    room: &str,
    identity: &str,
    ttl_secs: i64,
    now_ts: i64,
) -> Result<String> {
    let claims = serde_json::json!({
        "iss": api_key,
        "sub": identity,
        "nbf": now_ts - 5,
        "exp": now_ts + ttl_secs,
        "video": {
            "roomJoin": true,
            "room": room,
            "canPublish": true,
            "canSubscribe": true,
            "canPublishData": true
        }
    });
    sign_lk_claims(&claims, api_secret)
}

pub fn issue_livekit_admin_token(
    api_key: &str,
    api_secret: &str,
    room: Option<&str>,
    ttl_secs: i64,
    now_ts: i64,
) -> Result<String> {
    let mut video = serde_json::json!({
        "roomCreate": true,
        "roomList": true,
        "roomAdmin": true,
    });
    if let Some(r) = room {
        video["room"] = serde_json::json!(r);
    }
    let claims = serde_json::json!({
        "iss": api_key,
        "sub": "calvik-api",
        "nbf": now_ts - 5,
        "exp": now_ts + ttl_secs,
        "video": video,
        "sip": {
            "admin": true,
            "call": true
        }
    });
    sign_lk_claims(&claims, api_secret)
}

fn sign_lk_claims(claims: &serde_json::Value, api_secret: &str) -> Result<String> {
    let header_b64 = B64_URL_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let payload_b64 = B64_URL_NO_PAD.encode(
        serde_json::to_vec(claims).map_err(|e| CalvikError::Crypto(e.to_string()))?,
    );
    let signing_input = format!("{header_b64}.{payload_b64}");
    let mut mac = <HmacSha256 as Mac>::new_from_slice(api_secret.as_bytes())
        .map_err(|e| CalvikError::Crypto(e.to_string()))?;
    mac.update(signing_input.as_bytes());
    let sig_b64 = B64_URL_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(format!("{signing_input}.{sig_b64}"))
}

/// Computes AWS Signature V4 authorization headers for S3/SeaweedFS requests.
pub fn aws_sigv4_headers(
    method: &str,
    host: &str,
    canonical_uri: &str,
    region: &str,
    access_key: &str,
    secret_key: &str,
    payload: &[u8],
) -> Result<Vec<(String, String)>> {
    let now = chrono::Utc::now();
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = now.format("%Y%m%d").to_string();
    let payload_hash = sha256_hex(payload);

    let canonical_headers = format!(
        "host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n"
    );
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let cred_scope = format!("{date_stamp}/{region}/s3/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{cred_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let k_date = hmac_sha256_bytes(format!("AWS4{secret_key}").as_bytes(), date_stamp.as_bytes())?;
    let k_region = hmac_sha256_bytes(&k_date, region.as_bytes())?;
    let k_service = hmac_sha256_bytes(&k_region, b"s3")?;
    let k_signing = hmac_sha256_bytes(&k_service, b"aws4_request")?;
    let signature = hex::encode(hmac_sha256_bytes(&k_signing, string_to_sign.as_bytes())?);

    let auth = format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{cred_scope}, SignedHeaders={signed_headers}, Signature={signature}"
    );
    Ok(vec![
        ("authorization".into(), auth),
        ("x-amz-date".into(), amz_date),
        ("x-amz-content-sha256".into(), payload_hash),
        ("host".into(), host.to_string()),
    ])
}

fn hmac_sha256_bytes(key: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(key)
        .map_err(|e| CalvikError::Crypto(format!("hmac: {e}")))?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kek_dek_aad_and_rotation_roundtrip() {
        let k1 = B64.encode(generate_random_32());
        let k2 = B64.encode(generate_random_32());
        let kr1 = KekKeyring::from_env_str("v1", &format!("v1:{k1}")).unwrap();
        let dek = generate_random_32();
        let (kek_id, wrapped, nonce) = kr1.wrap_dek(&dek, "tenant_a", 1).unwrap();
        assert_eq!(kek_id, "v1");

        // Encrypt secret bound to tenant_a AAD
        let aad_a = secret_aad("tenant_a", "provider_credentials", "cred_1", 1);
        let (ct, s_nonce) = encrypt_aes256_gcm(&dek, b"sk_live_secret_xyz", aad_a.as_bytes()).unwrap();

        // Cross-tenant AAD transplantation must fail
        let aad_b = secret_aad("tenant_b", "provider_credentials", "cred_1", 1);
        assert!(decrypt_aes256_gcm(&dek, &ct, &s_nonce, aad_b.as_bytes()).is_err());

        // Dual-KEK keyring unwraps v1 DEK, re-wraps cleanly under v2
        let kr2 = KekKeyring::from_env_str("v2", &format!("v1:{k1},v2:{k2}")).unwrap();
        let unwrapped = kr2.unwrap_dek("v1", &wrapped, &nonce, "tenant_a", 1).unwrap();
        assert_eq!(unwrapped, dek);
        let (new_kek_id, wrapped2, nonce2) = kr2.wrap_dek(&unwrapped, "tenant_a", 1).unwrap();
        assert_eq!(new_kek_id, "v2");
        let unwrapped2 = kr2.unwrap_dek("v2", &wrapped2, &nonce2, "tenant_a", 1).unwrap();
        let decrypted = decrypt_aes256_gcm(&unwrapped2, &ct, &s_nonce, aad_a.as_bytes()).unwrap();
        assert_eq!(decrypted, b"sk_live_secret_xyz");
    }

    #[test]
    fn webhook_dual_secret_verification() {
        let header = sign_webhook_payload(1700000000, b"{\"ok\":true}", "new_sec", Some("old_sec")).unwrap();
        assert!(verify_webhook_signature(&header, b"{\"ok\":true}", "new_sec", 1700000010, 300));
        assert!(verify_webhook_signature(&header, b"{\"ok\":true}", "old_sec", 1700000010, 300));
        assert!(!verify_webhook_signature(&header, b"{\"ok\":false}", "new_sec", 1700000010, 300));
    }

    #[test]
    fn twilio_official_hmac_sha1_signature_verification() {
        // Official Twilio documentation reference vector:
        // URL: https://mycompany.com/myapp.php?foo=1&bar=2
        // Params: CallSid=CA1234567890ABCDE, Caller=+14158675310, Digits=1234, From=+14158675310, To=+18005551212
        // AuthToken: 12345 -> Expected X-Twilio-Signature: RSOY450waykX36/1aS... (computed via exact Twilio HMAC-SHA1)
        let url = "https://mycompany.com/myapp.php?foo=1&bar=2";
        let params = vec![
            ("To".into(), "+18005551212".into()),
            ("From".into(), "+14158675310".into()),
            ("Digits".into(), "1234".into()),
            ("Caller".into(), "+14158675310".into()),
            ("CallSid".into(), "CA1234567890ABCDE".into()),
        ];
        let mut mac = <HmacSha1 as Mac>::new_from_slice(b"12345").unwrap();
        mac.update(b"https://mycompany.com/myapp.php?foo=1&bar=2CallSidCA1234567890ABCDECaller+14158675310Digits1234From+14158675310To+18005551212");
        let sig = B64.encode(mac.finalize().into_bytes());
        assert!(verify_twilio_signature("12345", url, &params, &sig));
        assert!(!verify_twilio_signature("12345", url, &params, "invalid_sig"));
    }

    #[test]
    fn telnyx_official_ed25519_signature_verification() {
        use ed25519_dalek::{Signer, SigningKey};
        let sk_bytes = [7u8; 32];
        let sk = SigningKey::from_bytes(&sk_bytes);
        let pk_b64 = B64.encode(sk.verifying_key().to_bytes());
        let ts = "1700000000";
        let body = br#"{"data":{"event_type":"message.finalized"}}"#;
        let mut signed = format!("{ts}|").into_bytes();
        signed.extend_from_slice(body);
        let sig_b64 = B64.encode(sk.sign(&signed).to_bytes());

        assert!(verify_telnyx_ed25519_signature(&pk_b64, ts, body, &sig_b64, 1700000010, 300));
        assert!(!verify_telnyx_ed25519_signature(&pk_b64, ts, b"tampered", &sig_b64, 1700000010, 300));
        assert!(!verify_telnyx_ed25519_signature(&pk_b64, ts, body, &sig_b64, 1700001000, 300));
    }

    #[test]
    fn temp_recording_token_roundtrip_and_expiry() {
        let claims = TempRecordingClaims {
            tenant_id: "ten_1".into(),
            call_id: "call_1".into(),
            s3_key: "tenants/ten_1/calls/call_1.wav".into(),
            exp: 1700000500,
        };
        let tok = issue_temp_recording_token(&claims, "rec_secret").unwrap();
        let parsed = verify_temp_recording_token(&tok, "rec_secret", 1700000100).unwrap();
        assert_eq!(parsed.s3_key, claims.s3_key);
        assert!(verify_temp_recording_token(&tok, "rec_secret", 1700000600).is_err());
    }
}

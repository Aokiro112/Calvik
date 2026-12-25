use crate::error::{CalvikError, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use url::{Host, Url};

/// Checks whether an IP belongs to loopback, private, link-local, metadata, or reserved ranges.
pub fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_v4(v4),
        IpAddr::V6(v6) => is_forbidden_v6(v6),
    }
}

fn is_forbidden_v4(ip: Ipv4Addr) -> bool {
    let oct = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || (oct[0] == 100 && (oct[1] & 0b1100_0000) == 64)
        || oct[0] == 0
        || (oct[0] >= 224)
}

fn is_forbidden_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_forbidden_v4(v4);
    }
    let seg = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg[0] & 0xfe00) == 0xfc00
        || (seg[0] & 0xffc0) == 0xfe80
}

/// Validates webhook URL scheme and checks parsed host / resolved DNS IPs for SSRF protection.
pub fn validate_webhook_url(raw: &str, allow_private: bool) -> Result<Url> {
    let parsed = Url::parse(raw)
        .map_err(|e| CalvikError::Validation(format!("invalid webhook URL: {e}")))?;

    match parsed.scheme() {
        "https" => {}
        "http" if allow_private => {}
        "http" => {
            return Err(CalvikError::Validation(
                "webhook URL must use https:// in production".into(),
            ))
        }
        other => {
            return Err(CalvikError::Validation(format!(
                "unsupported webhook URL scheme '{other}'"
            )))
        }
    }

    let host = parsed
        .host()
        .ok_or_else(|| CalvikError::Validation("webhook URL missing host".into()))?;

    if !allow_private {
        match host {
            Host::Ipv4(v4) => {
                if is_forbidden_v4(v4) {
                    return Err(CalvikError::SsrfBlocked(v4.to_string()));
                }
            }
            Host::Ipv6(v6) => {
                if is_forbidden_v6(v6) {
                    return Err(CalvikError::SsrfBlocked(v6.to_string()));
                }
            }
            Host::Domain(domain) => {
                let d_lower = domain.to_ascii_lowercase();
                if d_lower == "localhost"
                    || d_lower.ends_with(".localhost")
                    || d_lower.ends_with(".internal")
                    || d_lower.ends_with(".local")
                {
                    return Err(CalvikError::SsrfBlocked(domain.to_string()));
                }
                let port = parsed.port_or_known_default().unwrap_or(443);
                if let Ok(addrs) = (domain, port).to_socket_addrs() {
                    for addr in addrs {
                        if is_forbidden_ip(addr.ip()) {
                            return Err(CalvikError::SsrfBlocked(format!(
                                "{domain} resolved to private IP {}",
                                addr.ip()
                            )));
                        }
                    }
                }
            }
        }
    }

    Ok(parsed)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NatsTarget {
    pub server_url: String,
    pub user_pass: Option<(String, String)>,
    pub token: Option<String>,
}

/// Extracts optional `user:password@` or `:token@` credentials from a NATS URL so
/// `async_nats::ConnectOptions` authenticates properly against password-protected servers.
pub fn parse_nats_target(raw: &str) -> NatsTarget {
    if let Ok(parsed) = Url::parse(raw) {
        let user = parsed.username();
        let pass = parsed.password();
        if !user.is_empty() || pass.is_some() {
            let host = parsed.host_str().unwrap_or("127.0.0.1");
            let port = parsed.port().unwrap_or(4222);
            let server_url = format!("{}://{host}:{port}", parsed.scheme());
            if !user.is_empty() {
                return NatsTarget {
                    server_url,
                    user_pass: Some((user.to_string(), pass.unwrap_or_default().to_string())),
                    token: None,
                };
            }
            return NatsTarget {
                server_url,
                user_pass: None,
                token: Some(pass.unwrap_or_default().to_string()),
            };
        }
    }
    NatsTarget {
        server_url: raw.to_string(),
        user_pass: None,
        token: None,
    }
}

/// Validates that production deployments never silently fall back to development or template secrets.
pub fn validate_production_secret(name: &str, value: &str, forbidden_defaults: &[&str]) -> Result<()> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("CHANGE_ME_")
        || trimmed.contains("CHANGE_ME_")
        || forbidden_defaults.iter().any(|d| trimmed == *d || trimmed.contains(d))
    {
        return Err(CalvikError::Validation(format!(
            "production configuration error: '{name}' must be set to a non-default secret"
        )));
    }
    Ok(())
}

pub fn is_production_env(calvik_env: &str) -> bool {
    calvik_env.trim().eq_ignore_ascii_case("production")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nats_target_parses_user_pass_and_plain_urls() {
        let auth = parse_nats_target("nats://calvik:secret@nats:4222");
        assert_eq!(auth.server_url, "nats://nats:4222");
        assert_eq!(auth.user_pass, Some(("calvik".into(), "secret".into())));
        let plain = parse_nats_target("nats://127.0.0.1:54222");
        assert_eq!(plain.server_url, "nats://127.0.0.1:54222");
        assert_eq!(plain.user_pass, None);
    }

    #[test]
    fn ssrf_blocks_loopback_metadata_and_private_ranges() {
        assert!(validate_webhook_url("http://127.0.0.1:8080/hook", false).is_err());
        assert!(validate_webhook_url("https://169.254.169.254/latest/meta-data", false).is_err());
        assert!(validate_webhook_url("https://10.0.0.5/hook", false).is_err());
        assert!(validate_webhook_url("https://[::1]/hook", false).is_err());
        assert!(validate_webhook_url("https://[fc00::1]/hook", false).is_err());
        assert!(validate_webhook_url("https://localhost/hook", false).is_err());
        assert!(validate_webhook_url("https://93.184.216.34/webhook", false).is_ok());
        assert!(validate_webhook_url("http://127.0.0.1:9999/hook", true).is_ok());
    }
}

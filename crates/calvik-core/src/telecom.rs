use crate::error::{CalvikError, Result};

/// Normalizes and strictly validates E.164 phone numbers (`+` followed by 7 to 15 digits).
pub fn normalize_e164(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('+') {
        return Err(CalvikError::Validation(format!(
            "phone number '{raw}' must be in E.164 format starting with '+'"
        )));
    }
    let digits: String = trimmed[1..].chars().filter(|c| !c.is_ascii_whitespace() && *c != '-').collect();
    if digits.len() < 7 || digits.len() > 15 || !digits.bytes().all(|b| b.is_ascii_digit()) || digits.starts_with('0') {
        return Err(CalvikError::Validation(format!(
            "invalid E.164 phone number '{raw}'"
        )));
    }
    Ok(format!("+{digits}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmsSegmentInfo {
    pub encoding: &'static str,
    pub segments: i32,
    pub units_used: usize,
}

/// Computes GSM-7 vs UCS-2 SMS segmentation accurately (70/67 for UCS-2, 160/153 for GSM-7).
pub fn calculate_sms_segments(body: &str) -> SmsSegmentInfo {
    if body.is_empty() {
        return SmsSegmentInfo {
            encoding: "GSM-7",
            segments: 1,
            units_used: 0,
        };
    }

    let mut gsm_septets = 0usize;
    let mut is_gsm = true;
    for ch in body.chars() {
        if is_gsm7_basic(ch) {
            gsm_septets += 1;
        } else if is_gsm7_ext(ch) {
            gsm_septets += 2;
        } else {
            is_gsm = false;
            break;
        }
    }

    if is_gsm {
        let segments = if gsm_septets <= 160 {
            1
        } else {
            ((gsm_septets + 152) / 153) as i32
        };
        SmsSegmentInfo {
            encoding: "GSM-7",
            segments,
            units_used: gsm_septets,
        }
    } else {
        let utf16_units: usize = body.encode_utf16().count();
        let segments = if utf16_units <= 70 {
            1
        } else {
            ((utf16_units + 66) / 67) as i32
        };
        SmsSegmentInfo {
            encoding: "UCS-2",
            segments,
            units_used: utf16_units,
        }
    }
}

fn is_gsm7_basic(ch: char) -> bool {
    matches!(
        ch,
        '@' | '£' | '$' | '¥' | 'è' | 'é' | 'ù' | 'ì' | 'ò' | 'Ç' | '\n' | 'Ø' | 'ø' | '\r'
            | 'Å' | 'å' | 'Δ' | '_' | 'Φ' | 'Γ' | 'Λ' | 'Ω' | 'Π' | 'Ψ' | 'Σ' | 'Θ' | 'Ξ'
            | 'Æ' | 'æ' | 'ß' | 'É' | ' ' | '!' | '"' | '#' | '¤' | '%' | '&' | '\'' | '(' | ')'
            | '*' | '+' | ',' | '-' | '.' | '/' | '0'..='9' | ':' | ';' | '<' | '=' | '>' | '?'
            | '¡' | 'A'..='Z' | 'Ä' | 'Ö' | 'Ñ' | 'Ü' | '§' | '¿' | 'a'..='z' | 'ä' | 'ö' | 'ñ'
            | 'ü' | 'à'
    )
}

fn is_gsm7_ext(ch: char) -> bool {
    matches!(ch, '^' | '{' | '}' | '\\' | '[' | '~' | ']' | '|' | '€')
}

pub fn is_opt_out_keyword(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_uppercase().as_str(),
        "STOP" | "STOPALL" | "UNSUBSCRIBE" | "CANCEL" | "END" | "QUIT"
    )
}

pub fn is_opt_in_keyword(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_uppercase().as_str(),
        "START" | "YES" | "UNSTOP"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn e164_validation_works() {
        assert_eq!(normalize_e164("+1 415-555-0199").unwrap(), "+14155550199");
        assert!(normalize_e164("4155550199").is_err());
        assert!(normalize_e164("+01234567").is_err());
        assert!(normalize_e164("+123").is_err());
    }

    #[test]
    fn sms_segmentation_handles_gsm7_and_ucs2() {
        let single = calculate_sms_segments(&"a".repeat(160));
        assert_eq!(single.encoding, "GSM-7");
        assert_eq!(single.segments, 1);

        let multi = calculate_sms_segments(&"a".repeat(161));
        assert_eq!(multi.segments, 2);

        let unicode = calculate_sms_segments(&"नमस्ते".repeat(15));
        assert_eq!(unicode.encoding, "UCS-2");
        assert_eq!(unicode.segments, 2);
    }
}

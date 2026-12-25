use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    Queued,
    Dispatching,
    Sent,
    Delivered,
    Read,
    Undelivered,
    Failed,
}

impl MessageStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Dispatching => "dispatching",
            Self::Sent => "sent",
            Self::Delivered => "delivered",
            Self::Read => "read",
            Self::Undelivered => "undelivered",
            Self::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "queued" => Some(Self::Queued),
            "dispatching" => Some(Self::Dispatching),
            "sent" => Some(Self::Sent),
            "delivered" => Some(Self::Delivered),
            "read" => Some(Self::Read),
            "undelivered" => Some(Self::Undelivered),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Delivered | Self::Read | Self::Undelivered | Self::Failed)
    }

    pub fn can_transition_to(&self, next: Self) -> bool {
        if *self == next {
            return true;
        }
        matches!(
            (self, next),
            (
                Self::Queued,
                Self::Dispatching | Self::Sent | Self::Delivered | Self::Read | Self::Failed
            ) | (
                Self::Dispatching,
                Self::Sent | Self::Delivered | Self::Read | Self::Undelivered | Self::Failed
            ) | (
                Self::Sent,
                Self::Delivered | Self::Read | Self::Undelivered | Self::Failed
            ) | (Self::Delivered, Self::Read)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallStatus {
    Initiated,
    Dialing,
    Ringing,
    EarlyMedia,
    InProgress,
    Transferring,
    Terminating,
    Completed,
    Busy,
    NoAnswer,
    Failed,
    Canceled,
}

impl CallStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Initiated => "initiated",
            Self::Dialing => "dialing",
            Self::Ringing => "ringing",
            Self::EarlyMedia => "early_media",
            Self::InProgress => "in_progress",
            Self::Transferring => "transferring",
            Self::Terminating => "terminating",
            Self::Completed => "completed",
            Self::Busy => "busy",
            Self::NoAnswer => "no_answer",
            Self::Failed => "failed",
            Self::Canceled => "canceled",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "initiated" => Some(Self::Initiated),
            "dialing" => Some(Self::Dialing),
            "ringing" => Some(Self::Ringing),
            "early_media" => Some(Self::EarlyMedia),
            "in_progress" => Some(Self::InProgress),
            "transferring" => Some(Self::Transferring),
            "terminating" => Some(Self::Terminating),
            "completed" => Some(Self::Completed),
            "busy" => Some(Self::Busy),
            "no_answer" => Some(Self::NoAnswer),
            "failed" => Some(Self::Failed),
            "canceled" => Some(Self::Canceled),
            _ => None,
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Busy | Self::NoAnswer | Self::Failed | Self::Canceled
        )
    }

    pub fn valid_previous_for(next: Self) -> &'static [&'static str] {
        match next {
            Self::Initiated => &[],
            Self::Dialing => &["initiated"],
            Self::Ringing => &["initiated", "dialing"],
            Self::EarlyMedia => &["initiated", "dialing", "ringing"],
            Self::InProgress => &["initiated", "dialing", "ringing", "early_media", "transferring"],
            Self::Transferring => &["in_progress"],
            Self::Terminating => &["dialing", "ringing", "early_media", "in_progress", "transferring"],
            Self::Completed => &["in_progress", "transferring", "terminating"],
            Self::Busy => &["initiated", "dialing", "ringing", "early_media"],
            Self::NoAnswer => &["initiated", "dialing", "ringing", "early_media"],
            Self::Failed => &[
                "initiated",
                "dialing",
                "ringing",
                "early_media",
                "in_progress",
                "transferring",
                "terminating",
            ],
            Self::Canceled => &["initiated", "dialing", "ringing", "early_media"],
        }
    }

    pub fn can_transition_to(&self, next: Self) -> bool {
        Self::valid_previous_for(next).contains(&self.as_str())
    }
}

/// Pre-answer SIP crankback rules from ARCHITECTURE.md Section 6A.4.
/// Failover ONLY happens on pre-answer infrastructure errors (`502/503/504/408/480` or timeout).
/// Never fail over on definitive callee rejection (`486 Busy`, `603 Decline`, `404 Invalid`) or post-answer calls.
pub fn should_failover_sip(sip_status: u16, call_already_answered: bool) -> bool {
    if call_already_answered {
        return false;
    }
    matches!(sip_status, 408 | 480 | 500 | 502 | 503 | 504)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monotonic_message_state_blocks_regression() {
        assert!(MessageStatus::Queued.can_transition_to(MessageStatus::Sent));
        assert!(MessageStatus::Sent.can_transition_to(MessageStatus::Delivered));
        assert!(!MessageStatus::Delivered.can_transition_to(MessageStatus::Sent));
        assert!(!MessageStatus::Failed.can_transition_to(MessageStatus::Delivered));
    }

    #[test]
    fn monotonic_call_state_blocks_regression() {
        assert!(CallStatus::Dialing.can_transition_to(CallStatus::InProgress));
        assert!(CallStatus::InProgress.can_transition_to(CallStatus::Completed));
        assert!(!CallStatus::Completed.can_transition_to(CallStatus::Ringing));
        assert!(!CallStatus::Completed.can_transition_to(CallStatus::InProgress));
    }

    #[test]
    fn sip_failover_crankback_rules() {
        assert!(should_failover_sip(503, false));
        assert!(should_failover_sip(504, false));
        assert!(should_failover_sip(408, false));
        assert!(!should_failover_sip(486, false)); // Busy
        assert!(!should_failover_sip(603, false)); // Decline
        assert!(!should_failover_sip(404, false)); // Not found
        assert!(!should_failover_sip(503, true)); // Already answered
    }
}

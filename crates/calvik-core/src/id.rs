use uuid::Uuid;

pub fn new_uuid_v7() -> Uuid {
    Uuid::now_v7()
}

pub fn prefixed_id(prefix: &str) -> String {
    format!("{}_{}", prefix, Uuid::now_v7().simple())
}

pub fn canonical_billing_key(
    resource_type: &str,
    resource_id: &str,
    phase: &str,
    unit_index: i64,
) -> String {
    format!("{resource_type}:{resource_id}:{phase}:{unit_index}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_key_is_deterministic() {
        let a = canonical_billing_key("msg", "01941234", "seg", 1);
        let b = canonical_billing_key("msg", "01941234", "seg", 1);
        assert_eq!(a, b);
        assert_eq!(a, "msg:01941234:seg:1");
    }
}

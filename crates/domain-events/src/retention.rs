use jixia_contracts::OutboxStatus;

pub const OUTBOX_DISPATCHED_RETENTION_DAYS: i64 = 30;
pub const AUDIT_HOT_RETENTION_DAYS: i64 = 365;

pub fn is_outbox_retention_eligible(
    status: OutboxStatus,
    dispatched_at_millis: Option<i64>,
    cutoff_millis: i64,
) -> bool {
    matches!(status, OutboxStatus::Dispatched)
        && dispatched_at_millis.is_some_and(|dispatched_at| dispatched_at < cutoff_millis)
}

#![forbid(unsafe_code)]

//! Pure outbox delivery, derivation, retention and consumer receipt rules.

pub mod derivation;
pub mod error;
pub mod policy;
pub mod receipt;
pub mod retention;

pub use derivation::{plan_derived_event, DerivedEventPlan, HostEventRef};
pub use error::EventsError;
pub use policy::{
    BackoffPolicy, DeadLetterReason, DeliveryOutcome, DispatchAction, DEFAULT_BASE_BACKOFF_MS,
    DEFAULT_BATCH_SIZE, DEFAULT_IDLE_WAIT_MS, DEFAULT_MAX_ATTEMPTS, DEFAULT_MAX_BACKOFF_MS,
    DEFAULT_RETENTION_INTERVAL_SECS, MAX_BACKOFF_MS_CEILING, MAX_BASE_BACKOFF_MS, MAX_BATCH_SIZE,
    MAX_IDLE_WAIT_MS, MAX_MAX_ATTEMPTS, MAX_RETENTION_INTERVAL_SECS, MIN_BASE_BACKOFF_MS,
    MIN_IDLE_WAIT_MS, MIN_MAX_ATTEMPTS, MIN_MAX_BACKOFF_MS, MIN_RETENTION_INTERVAL_SECS,
};
pub use receipt::{receipt_key, ConsumerName, ReceiptKey};
pub use retention::{
    is_outbox_retention_eligible, AUDIT_HOT_RETENTION_DAYS, OUTBOX_DISPATCHED_RETENTION_DAYS,
};

use crate::error::EventsError;

pub const DEFAULT_MAX_ATTEMPTS: u32 = 5;
pub const MIN_MAX_ATTEMPTS: u32 = 1;
pub const MAX_MAX_ATTEMPTS: u32 = 20;
pub const DEFAULT_BASE_BACKOFF_MS: u64 = 1_000;
pub const MIN_BASE_BACKOFF_MS: u64 = 100;
pub const MAX_BASE_BACKOFF_MS: u64 = 60_000;
pub const DEFAULT_MAX_BACKOFF_MS: u64 = 3_600_000;
pub const MIN_MAX_BACKOFF_MS: u64 = 1_000;
pub const MAX_BACKOFF_MS_CEILING: u64 = 86_400_000;
pub const DEFAULT_BATCH_SIZE: u32 = 50;
pub const MAX_BATCH_SIZE: u32 = 500;
pub const DEFAULT_IDLE_WAIT_MS: u64 = 1_000;
pub const MIN_IDLE_WAIT_MS: u64 = 50;
pub const MAX_IDLE_WAIT_MS: u64 = 60_000;
pub const DEFAULT_RETENTION_INTERVAL_SECS: u64 = 3_600;
pub const MIN_RETENTION_INTERVAL_SECS: u64 = 60;
pub const MAX_RETENTION_INTERVAL_SECS: u64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackoffPolicy {
    max_attempts: u32,
    base_delay_ms: u64,
    max_delay_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryOutcome {
    Delivered,
    RetryableFailure,
    PermanentFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeadLetterReason {
    RetryBudgetExhausted,
    PermanentFailure,
    InvalidEnvelope,
    UnsupportedEventVersion,
    HopLimitExceeded,
}

impl DeadLetterReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RetryBudgetExhausted => "retry_budget_exhausted",
            Self::PermanentFailure => "permanent_failure",
            Self::InvalidEnvelope => "invalid_envelope",
            Self::UnsupportedEventVersion => "unsupported_event_version",
            Self::HopLimitExceeded => "hop_limit_exceeded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchAction {
    MarkDispatched {
        attempts: u32,
    },
    RetryLater {
        attempts: u32,
        delay_ms: u64,
    },
    DeadLetter {
        attempts: u32,
        reason: DeadLetterReason,
    },
}

impl BackoffPolicy {
    pub fn new(
        max_attempts: u32,
        base_delay_ms: u64,
        max_delay_ms: u64,
    ) -> Result<Self, EventsError> {
        if !(MIN_MAX_ATTEMPTS..=MAX_MAX_ATTEMPTS).contains(&max_attempts) {
            return Err(EventsError::InvalidBackoffPolicy {
                reason: "max_attempts must be between 1 and 20",
            });
        }
        if !(MIN_BASE_BACKOFF_MS..=MAX_BASE_BACKOFF_MS).contains(&base_delay_ms) {
            return Err(EventsError::InvalidBackoffPolicy {
                reason: "base_delay_ms must be between 100 and 60000",
            });
        }
        if !(MIN_MAX_BACKOFF_MS..=MAX_BACKOFF_MS_CEILING).contains(&max_delay_ms) {
            return Err(EventsError::InvalidBackoffPolicy {
                reason: "max_delay_ms must be between 1000 and 86400000",
            });
        }
        if max_delay_ms < base_delay_ms {
            return Err(EventsError::InvalidBackoffPolicy {
                reason: "max_delay_ms must be greater than or equal to base_delay_ms",
            });
        }
        Ok(Self {
            max_attempts,
            base_delay_ms,
            max_delay_ms,
        })
    }

    pub const fn max_attempts(&self) -> u32 {
        self.max_attempts
    }

    pub const fn base_delay_ms(&self) -> u64 {
        self.base_delay_ms
    }

    pub const fn max_delay_ms(&self) -> u64 {
        self.max_delay_ms
    }

    pub fn delay_ms_for_attempt(&self, attempts_after_failure: u32) -> u64 {
        let exponent = attempts_after_failure.saturating_sub(1).min(u128::BITS - 1);
        let factor = 1_u128 << exponent;
        let raw = u128::from(self.base_delay_ms).saturating_mul(factor);
        let capped = raw.min(u128::from(self.max_delay_ms));
        u64::try_from(capped).unwrap_or(self.max_delay_ms)
    }

    pub fn plan(
        &self,
        current_attempts: u32,
        outcome: DeliveryOutcome,
    ) -> Result<DispatchAction, EventsError> {
        if current_attempts >= self.max_attempts {
            return Err(EventsError::InvalidAttemptState {
                current_attempts,
                max_attempts: self.max_attempts,
            });
        }
        let attempts = current_attempts
            .checked_add(1)
            .ok_or(EventsError::InvalidAttemptState {
                current_attempts,
                max_attempts: self.max_attempts,
            })?;
        if attempts > self.max_attempts {
            return Err(EventsError::InvalidAttemptState {
                current_attempts,
                max_attempts: self.max_attempts,
            });
        }
        match outcome {
            DeliveryOutcome::Delivered => Ok(DispatchAction::MarkDispatched { attempts }),
            DeliveryOutcome::PermanentFailure => Ok(DispatchAction::DeadLetter {
                attempts,
                reason: DeadLetterReason::PermanentFailure,
            }),
            DeliveryOutcome::RetryableFailure if attempts >= self.max_attempts => {
                Ok(DispatchAction::DeadLetter {
                    attempts,
                    reason: DeadLetterReason::RetryBudgetExhausted,
                })
            }
            DeliveryOutcome::RetryableFailure => Ok(DispatchAction::RetryLater {
                attempts,
                delay_ms: self.delay_ms_for_attempt(attempts),
            }),
        }
    }
}

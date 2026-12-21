use super::repository::{self, ClaimedOutboxRow};
use super::retention::{self, RetentionReport};
use super::transport::{DeliveryError, EventTransport};
use super::{DeadLetterReason, ShutdownSignal};
use crate::records::principal_id_from_parts;
use crate::{DbPools, KernelError, PgSystemTenantTx};
use jixia_contracts::{
    EventEnvelope, EventId, EventPayload, OutboxEvent, OutboxStatus, TenantId, UtcTimestamp,
};
use jixia_domain_events::{
    BackoffPolicy, DeliveryOutcome, DispatchAction, MAX_BATCH_SIZE, MAX_IDLE_WAIT_MS,
    MAX_RETENTION_INTERVAL_SECS, MIN_IDLE_WAIT_MS, MIN_RETENTION_INTERVAL_SECS,
};
use jixia_kernel_boundary::{SystemContext, SystemPurpose};
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

const MIN_BATCH_SIZE: u32 = 1;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DispatchReport {
    pub tenants_scanned: u32,
    pub delivered: u32,
    pub retried: u32,
    pub dead_lettered: u32,
}

#[derive(Default, Clone, Copy)]
struct BatchCounts {
    delivered: u32,
    retried: u32,
    dead_lettered: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchRoundSignal {
    FullSuccess,
    PartialProgress,
    ZeroProgressFailure,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DispatcherBackoffState {
    dispatch_error_streak: u32,
    clock_error_streak: u32,
    retention_error_streak: u32,
}

impl DispatcherBackoffState {
    pub const fn new() -> Self {
        Self {
            dispatch_error_streak: 0,
            clock_error_streak: 0,
            retention_error_streak: 0,
        }
    }

    pub const fn dispatch_error_streak(&self) -> u32 {
        self.dispatch_error_streak
    }

    pub const fn clock_error_streak(&self) -> u32 {
        self.clock_error_streak
    }

    pub const fn retention_error_streak(&self) -> u32 {
        self.retention_error_streak
    }

    pub fn on_dispatch_outcome(
        &mut self,
        signal: DispatchRoundSignal,
        policy: &BackoffPolicy,
        idle_wait: Duration,
    ) -> Option<Duration> {
        match signal {
            DispatchRoundSignal::FullSuccess => {
                self.dispatch_error_streak = 0;
                None
            }
            DispatchRoundSignal::PartialProgress => Some(error_backoff(policy, 1).min(idle_wait)),
            DispatchRoundSignal::ZeroProgressFailure => {
                self.dispatch_error_streak = self.dispatch_error_streak.saturating_add(1);
                Some(error_backoff(policy, self.dispatch_error_streak))
            }
        }
    }

    pub fn on_clock_outcome(&mut self, success: bool, policy: &BackoffPolicy) -> Option<Duration> {
        if success {
            self.clock_error_streak = 0;
            None
        } else {
            self.clock_error_streak = self.clock_error_streak.saturating_add(1);
            Some(error_backoff(policy, self.clock_error_streak))
        }
    }

    pub fn on_retention_outcome(
        &mut self,
        success: bool,
        policy: &BackoffPolicy,
    ) -> Option<Duration> {
        if success {
            self.retention_error_streak = 0;
            None
        } else {
            self.retention_error_streak = self.retention_error_streak.saturating_add(1);
            Some(error_backoff(policy, self.retention_error_streak))
        }
    }
}

struct DispatchRoundOutcome {
    report: DispatchReport,
    first_error: Option<KernelError>,
    failed_tenants: u32,
}

impl DispatchRoundOutcome {
    fn signal(&self) -> DispatchRoundSignal {
        if self.first_error.is_none() {
            DispatchRoundSignal::FullSuccess
        } else if self.report.delivered > 0
            || self.report.retried > 0
            || self.report.dead_lettered > 0
        {
            DispatchRoundSignal::PartialProgress
        } else {
            DispatchRoundSignal::ZeroProgressFailure
        }
    }
}

pub struct OutboxDispatcher {
    pools: Arc<DbPools>,
    transport: Arc<dyn EventTransport>,
    policy: BackoffPolicy,
    batch_size: u32,
    idle_wait: Duration,
    retention_interval: Duration,
}

impl OutboxDispatcher {
    pub fn new(
        pools: Arc<DbPools>,
        transport: Arc<dyn EventTransport>,
        policy: BackoffPolicy,
        batch_size: u32,
        idle_wait: Duration,
        retention_interval: Duration,
    ) -> Result<Self, KernelError> {
        if !(MIN_BATCH_SIZE..=MAX_BATCH_SIZE).contains(&batch_size) {
            return Err(KernelError::InvalidConfiguration(
                "outbox batch_size must be between 1 and 500".to_owned(),
            ));
        }
        let idle_wait_ms = idle_wait.as_millis();
        if !(u128::from(MIN_IDLE_WAIT_MS)..=u128::from(MAX_IDLE_WAIT_MS)).contains(&idle_wait_ms) {
            return Err(KernelError::InvalidConfiguration(
                "outbox idle_wait must be between 50 and 60000 milliseconds".to_owned(),
            ));
        }
        let retention_secs = retention_interval.as_secs();
        if !(MIN_RETENTION_INTERVAL_SECS..=MAX_RETENTION_INTERVAL_SECS).contains(&retention_secs)
            || retention_interval.subsec_nanos() != 0
        {
            return Err(KernelError::InvalidConfiguration(
                "outbox retention_interval must be between 60 and 86400 seconds".to_owned(),
            ));
        }
        Ok(Self {
            pools,
            transport,
            policy,
            batch_size,
            idle_wait,
            retention_interval,
        })
    }

    pub const fn policy(&self) -> BackoffPolicy {
        self.policy
    }

    pub const fn batch_size(&self) -> u32 {
        self.batch_size
    }

    pub const fn idle_wait(&self) -> Duration {
        self.idle_wait
    }

    pub const fn retention_interval(&self) -> Duration {
        self.retention_interval
    }

    pub async fn run_once(&self) -> Result<DispatchReport, KernelError> {
        let outcome = self.run_once_inner(None).await;
        if let Some(error) = outcome.first_error {
            return Err(error);
        }
        Ok(outcome.report)
    }

    async fn run_once_inner(
        &self,
        mut shutdown: Option<&mut ShutdownSignal>,
    ) -> DispatchRoundOutcome {
        let tenants = match repository::dispatch_tenant_ids(&self.pools).await {
            Ok(tenants) => tenants,
            Err(error) => {
                return DispatchRoundOutcome {
                    report: DispatchReport::default(),
                    first_error: Some(error),
                    failed_tenants: 0,
                };
            }
        };
        let mut report = DispatchReport::default();
        let mut first_error: Option<KernelError> = None;
        let mut failed_tenants: u32 = 0;
        for tenant_id in tenants {
            if shutdown
                .as_deref_mut()
                .is_some_and(ShutdownSignal::is_complete)
            {
                break;
            }
            report.tenants_scanned = report.tenants_scanned.saturating_add(1);
            match self.dispatch_tenant(tenant_id).await {
                Ok(counts) => {
                    report.delivered = report.delivered.saturating_add(counts.delivered);
                    report.retried = report.retried.saturating_add(counts.retried);
                    report.dead_lettered =
                        report.dead_lettered.saturating_add(counts.dead_lettered);
                }
                Err(error) => {
                    tracing::error!(
                        tenant_id = %tenant_id,
                        error = %error,
                        "outbox_dispatch_tenant_failed"
                    );
                    failed_tenants = failed_tenants.saturating_add(1);
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }
        if first_error.is_some() {
            return DispatchRoundOutcome {
                report,
                first_error,
                failed_tenants,
            };
        }
        tracing::info!(
            tenants_scanned = report.tenants_scanned,
            delivered = report.delivered,
            retried = report.retried,
            dead_lettered = report.dead_lettered,
            "outbox_dispatch_round_completed"
        );
        DispatchRoundOutcome {
            report,
            first_error: None,
            failed_tenants,
        }
    }

    pub async fn run_retention_once(&self) -> Result<RetentionReport, KernelError> {
        retention::run_retention_pass(&self.pools, None).await
    }

    pub async fn run_forever<F>(&self, shutdown: F) -> Result<(), KernelError>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let mut shutdown = ShutdownSignal::new(shutdown);
        let mut retention_deadline_ms =
            match next_retention_deadline_ms(&self.pools, self.retention_interval).await {
                Ok(deadline) => deadline,
                Err(error) => {
                    tracing::error!(error = %error, "outbox_dispatcher_fatal_error");
                    return Err(error);
                }
            };
        let mut backoff_state = DispatcherBackoffState::new();
        loop {
            if shutdown.is_complete() {
                break;
            }
            let outcome = self.run_once_inner(Some(&mut shutdown)).await;
            let signal = outcome.signal();
            if let Some(error) = outcome.first_error {
                if !is_transient_dispatch_error(&error) {
                    tracing::error!(error = %error, "outbox_dispatcher_fatal_error");
                    return Err(error);
                }
                tracing::error!(
                    error = %error,
                    failed_tenants = outcome.failed_tenants,
                    partial_progress = matches!(signal, DispatchRoundSignal::PartialProgress),
                    "outbox_dispatch_transient_error"
                );
                if let Some(delay) =
                    backoff_state.on_dispatch_outcome(signal, &self.policy, self.idle_wait)
                {
                    if wait_for_shutdown(&mut shutdown, delay).await {
                        break;
                    }
                }
                continue;
            }
            let report = outcome.report;
            let _ = backoff_state.on_dispatch_outcome(
                DispatchRoundSignal::FullSuccess,
                &self.policy,
                self.idle_wait,
            );
            if shutdown.is_complete() {
                break;
            }
            let (now_ms, due_ms) = match db_clock_and_next_due(&self.pools).await {
                Ok(values) => {
                    let _ = backoff_state.on_clock_outcome(true, &self.policy);
                    values
                }
                Err(error) => {
                    if !is_transient_dispatch_error(&error) {
                        tracing::error!(error = %error, "outbox_dispatcher_fatal_error");
                        return Err(error);
                    }
                    tracing::error!(error = %error, "outbox_dispatch_transient_error");
                    let delay = match backoff_state.on_clock_outcome(false, &self.policy) {
                        Some(delay) => delay,
                        None => error_backoff(&self.policy, 1),
                    };
                    if wait_for_shutdown(&mut shutdown, delay).await {
                        break;
                    }
                    continue;
                }
            };
            if now_ms >= retention_deadline_ms {
                match retention::run_retention_pass(&self.pools, Some(&mut shutdown)).await {
                    Ok(report) => {
                        tracing::info!(
                            tenants_scanned = report.tenants_scanned,
                            deleted = report.deleted,
                            "outbox_retention_completed"
                        );
                        match next_retention_deadline_ms(&self.pools, self.retention_interval).await
                        {
                            Ok(deadline) => {
                                retention_deadline_ms = deadline;
                                let _ = backoff_state.on_retention_outcome(true, &self.policy);
                            }
                            Err(error) => {
                                if !is_transient_dispatch_error(&error) {
                                    tracing::error!(
                                        error = %error,
                                        "outbox_dispatcher_fatal_error"
                                    );
                                    return Err(error);
                                }
                                tracing::error!(
                                    error = %error,
                                    "outbox_retention_transient_error"
                                );
                                let delay =
                                    match backoff_state.on_retention_outcome(false, &self.policy) {
                                        Some(delay) => delay,
                                        None => error_backoff(&self.policy, 1),
                                    };
                                retention_deadline_ms =
                                    now_ms.saturating_add(duration_millis_i64(delay));
                            }
                        }
                    }
                    Err(error) => {
                        if !is_transient_dispatch_error(&error) {
                            tracing::error!(error = %error, "outbox_dispatcher_fatal_error");
                            return Err(error);
                        }
                        tracing::error!(error = %error, "outbox_retention_transient_error");
                        let delay = match backoff_state.on_retention_outcome(false, &self.policy) {
                            Some(delay) => delay,
                            None => error_backoff(&self.policy, 1),
                        };
                        retention_deadline_ms = now_ms.saturating_add(duration_millis_i64(delay));
                    }
                }
                continue;
            }
            let round_busy = report.delivered > 0 || report.retried > 0 || report.dead_lettered > 0;
            if round_busy {
                continue;
            }
            let idle_cap = i64::try_from(self.idle_wait.as_millis()).unwrap_or(i64::MAX);
            let mut wait_ms = idle_cap;
            if let Some(due_ms) = due_ms {
                let until_due = due_ms.saturating_sub(now_ms);
                if until_due > 0 {
                    wait_ms = wait_ms.min(until_due);
                }
            }
            wait_ms = wait_ms.min(retention_deadline_ms.saturating_sub(now_ms).max(0));
            if wait_ms <= 0 {
                continue;
            }
            if wait_for_shutdown(&mut shutdown, Duration::from_millis(wait_ms as u64)).await {
                break;
            }
        }
        tracing::info!("outbox_dispatcher_stopped");
        Ok(())
    }

    async fn dispatch_tenant(&self, tenant_id: TenantId) -> Result<BatchCounts, KernelError> {
        let mut tx = self
            .pools
            .begin_system_tenant_tx(SystemContext::new(SystemPurpose::OutboxDispatch), tenant_id)
            .await?;
        let outcome = self.process_tenant_batch(&mut tx, tenant_id).await;
        match outcome {
            Ok(counts) => {
                tx.commit().await?;
                Ok(counts)
            }
            Err(error) => {
                if let Err(rollback_error) = tx.rollback().await {
                    tracing::error!(
                        tenant_id = %tenant_id,
                        error = %rollback_error,
                        "outbox_dispatch_rollback_failed"
                    );
                }
                Err(error)
            }
        }
    }

    async fn process_tenant_batch(
        &self,
        tx: &mut PgSystemTenantTx<'_>,
        tenant_id: TenantId,
    ) -> Result<BatchCounts, KernelError> {
        let rows = repository::claim_pending_events(tx, tenant_id, self.batch_size).await?;
        let actor_texts: Vec<String> = rows
            .iter()
            .filter_map(|row| row.actor_text.clone())
            .collect();
        let actor_kinds = repository::lookup_actor_kinds(tx, tenant_id, &actor_texts).await?;
        let mut counts = BatchCounts::default();
        for row in rows {
            let event_id = EventId::parse(&format!("evt_{}", row.id_text))?;
            let stored_attempts = u32::try_from(row.attempts).unwrap_or(0);
            if stored_attempts >= self.policy.max_attempts() {
                let affected =
                    repository::mark_event_dead_letter(tx, tenant_id, event_id, stored_attempts)
                        .await?;
                ensure_single_update(affected)?;
                log_dead_letter(
                    &row,
                    event_id,
                    tenant_id,
                    stored_attempts,
                    DeadLetterReason::RetryBudgetExhausted,
                );
                counts.dead_lettered = counts.dead_lettered.saturating_add(1);
                continue;
            }
            if row.status != "pending" || row.dispatched_at.is_some() || row.attempts < 0 {
                let attempts = stored_attempts.saturating_add(1);
                let affected =
                    repository::mark_event_dead_letter(tx, tenant_id, event_id, attempts).await?;
                ensure_single_update(affected)?;
                log_dead_letter(
                    &row,
                    event_id,
                    tenant_id,
                    attempts,
                    DeadLetterReason::InvalidEnvelope,
                );
                counts.dead_lettered = counts.dead_lettered.saturating_add(1);
                continue;
            }
            match decode_event_envelope(&row, tenant_id, event_id, &actor_kinds) {
                Err(reason) => {
                    let attempts = stored_attempts.saturating_add(1);
                    let affected =
                        repository::mark_event_dead_letter(tx, tenant_id, event_id, attempts)
                            .await?;
                    ensure_single_update(affected)?;
                    log_dead_letter(&row, event_id, tenant_id, attempts, reason);
                    counts.dead_lettered = counts.dead_lettered.saturating_add(1);
                }
                Ok(envelope) => {
                    let outcome = match self.transport.deliver(&envelope).await {
                        Ok(receipt) if receipt.accepted => DeliveryOutcome::Delivered,
                        Ok(_) => {
                            tracing::warn!(
                                event_id = %event_id,
                                tenant_id = %tenant_id,
                                event_type = envelope.event_type.as_str(),
                                reason = "transport_not_accepted",
                                "outbox_event_delivery_failed_retryable"
                            );
                            DeliveryOutcome::RetryableFailure
                        }
                        Err(DeliveryError::Retryable { reason }) => {
                            tracing::warn!(
                                event_id = %event_id,
                                tenant_id = %tenant_id,
                                event_type = envelope.event_type.as_str(),
                                reason,
                                "outbox_event_delivery_failed_retryable"
                            );
                            DeliveryOutcome::RetryableFailure
                        }
                        Err(DeliveryError::Permanent { reason }) => {
                            tracing::warn!(
                                event_id = %event_id,
                                tenant_id = %tenant_id,
                                event_type = envelope.event_type.as_str(),
                                reason,
                                "outbox_event_delivery_failed_permanent"
                            );
                            DeliveryOutcome::PermanentFailure
                        }
                    };
                    let action = match self.policy.plan(stored_attempts, outcome) {
                        Ok(action) => action,
                        Err(_) => DispatchAction::DeadLetter {
                            attempts: stored_attempts,
                            reason: DeadLetterReason::RetryBudgetExhausted,
                        },
                    };
                    match action {
                        DispatchAction::MarkDispatched { attempts } => {
                            let affected = repository::mark_event_dispatched(
                                tx, tenant_id, event_id, attempts,
                            )
                            .await?;
                            ensure_single_update(affected)?;
                            let causation_id = envelope
                                .causation_id
                                .map(|value| value.to_string())
                                .unwrap_or_default();
                            tracing::info!(
                                event_id = %event_id,
                                event_type = envelope.event_type.as_str(),
                                event_version = envelope.event_version,
                                tenant_id = %tenant_id,
                                attempts,
                                status = "dispatched",
                                correlation_id = %envelope.correlation_id,
                                causation_id = %causation_id,
                                hop_count = envelope.hop_count,
                                "outbox_event_dispatched"
                            );
                            counts.delivered = counts.delivered.saturating_add(1);
                        }
                        DispatchAction::RetryLater { attempts, delay_ms } => {
                            let affected = repository::mark_event_retry(
                                tx, tenant_id, event_id, attempts, delay_ms,
                            )
                            .await?;
                            ensure_single_update(affected)?;
                            tracing::warn!(
                                event_id = %event_id,
                                event_type = envelope.event_type.as_str(),
                                tenant_id = %tenant_id,
                                attempts,
                                delay_ms,
                                status = "pending",
                                "outbox_event_retry_scheduled"
                            );
                            counts.retried = counts.retried.saturating_add(1);
                        }
                        DispatchAction::DeadLetter { attempts, reason } => {
                            let affected = repository::mark_event_dead_letter(
                                tx, tenant_id, event_id, attempts,
                            )
                            .await?;
                            ensure_single_update(affected)?;
                            log_dead_letter(&row, event_id, tenant_id, attempts, reason);
                            counts.dead_lettered = counts.dead_lettered.saturating_add(1);
                        }
                    }
                }
            }
        }
        Ok(counts)
    }
}

fn ensure_single_update(affected: u64) -> Result<(), KernelError> {
    if affected == 1 {
        Ok(())
    } else {
        Err(KernelError::Database(sqlx::Error::RowNotFound))
    }
}

fn log_dead_letter(
    row: &ClaimedOutboxRow,
    event_id: EventId,
    tenant_id: TenantId,
    attempts: u32,
    reason: DeadLetterReason,
) {
    tracing::warn!(
        event_id = %event_id,
        event_type = %row.event_type,
        tenant_id = %tenant_id,
        attempts,
        status = "dead_letter",
        reason = reason.as_str(),
        correlation_id = %row.correlation_text,
        causation_id = row.causation_text.as_deref().unwrap_or(""),
        hop_count = row.hop_count,
        "outbox_event_dead_lettered"
    );
}

fn decode_event_envelope(
    row: &ClaimedOutboxRow,
    tenant_id: TenantId,
    event_id: EventId,
    actor_kinds: &HashMap<String, String>,
) -> Result<EventEnvelope, DeadLetterReason> {
    if row.event_version != 1 {
        return Err(if row.event_version < 1 {
            DeadLetterReason::InvalidEnvelope
        } else {
            DeadLetterReason::UnsupportedEventVersion
        });
    }
    let raw_hop = u8::try_from(row.hop_count).map_err(|_| DeadLetterReason::InvalidEnvelope)?;
    if raw_hop > jixia_contracts::MAX_EVENT_HOP_COUNT {
        return Err(DeadLetterReason::InvalidEnvelope);
    }
    let actor_principal_id = match row.actor_text.as_deref() {
        None => None,
        Some(actor_text) => {
            let kind = actor_kinds
                .get(actor_text)
                .ok_or(DeadLetterReason::InvalidEnvelope)?;
            Some(
                principal_id_from_parts(kind, actor_text)
                    .map_err(|_| DeadLetterReason::InvalidEnvelope)?,
            )
        }
    };
    let available_at = UtcTimestamp::from_jiff(row.available_at.to_jiff()).to_canonical_string();
    let created_at = UtcTimestamp::from_jiff(row.created_at.to_jiff()).to_canonical_string();
    let dispatched_at = row
        .dispatched_at
        .map(|value| UtcTimestamp::from_jiff(value.to_jiff()).to_canonical_string());
    let outbox_value = serde_json::json!({
        "id": format!("evt_{}", row.id_text),
        "tenant_id": format!("tnt_{}", row.tenant_text),
        "event_type": row.event_type,
        "event_version": row.event_version,
        "correlation_id": row.correlation_text,
        "causation_id": row.causation_text,
        "hop_count": raw_hop,
        "actor_principal_id": actor_principal_id.map(|value| value.to_external()),
        "payload": row.payload,
        "status": row.status,
        "attempts": row.attempts,
        "available_at": available_at,
        "dispatched_at": dispatched_at,
        "created_at": created_at,
    });
    let outbox: OutboxEvent =
        serde_json::from_value(outbox_value).map_err(|_| DeadLetterReason::InvalidEnvelope)?;
    if outbox.id != event_id || outbox.tenant_id != tenant_id {
        return Err(DeadLetterReason::InvalidEnvelope);
    }
    if outbox.status != OutboxStatus::Pending {
        return Err(DeadLetterReason::InvalidEnvelope);
    }
    let payload: EventPayload = outbox.payload;
    let envelope = EventEnvelope {
        event_id: outbox.id,
        event_type: outbox.event_type,
        event_version: outbox.event_version,
        tenant_id: outbox.tenant_id,
        correlation_id: outbox.correlation_id,
        causation_id: outbox.causation_id,
        hop_count: outbox.hop_count,
        actor_principal_id: outbox.actor_principal_id,
        payload,
        occurred_at: outbox.created_at,
    };
    envelope
        .validate()
        .map_err(|_| DeadLetterReason::InvalidEnvelope)?;
    Ok(envelope)
}

fn is_transient_dispatch_error(error: &KernelError) -> bool {
    matches!(error, KernelError::Database(_) | KernelError::Migration(_))
}

fn error_backoff(policy: &BackoffPolicy, streak: u32) -> Duration {
    let attempts = streak.max(1);
    Duration::from_millis(policy.delay_ms_for_attempt(attempts))
}

fn duration_millis_i64(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

async fn db_clock_and_next_due(pools: &DbPools) -> Result<(i64, Option<i64>), KernelError> {
    let row: (i64, Option<i64>) = sqlx::query_as(
        "SELECT (extract(epoch FROM now()) * 1000)::bigint, \
                (extract(epoch FROM runtime.outbox_next_due_at()) * 1000)::bigint",
    )
    .fetch_one(pools.main_pool_internal())
    .await?;
    Ok(row)
}

async fn next_retention_deadline_ms(
    pools: &DbPools,
    retention_interval: Duration,
) -> Result<i64, KernelError> {
    let deadline: i64 = sqlx::query_scalar(
        "SELECT (extract(epoch FROM now() + make_interval(secs => $1)) * 1000)::bigint",
    )
    .bind(retention_interval.as_secs_f64())
    .fetch_one(pools.main_pool_internal())
    .await?;
    Ok(deadline)
}

async fn wait_for_shutdown(shutdown: &mut ShutdownSignal, duration: Duration) -> bool {
    let sleep = sqlx::__rt::sleep(duration);
    let mut sleep = std::pin::pin!(sleep);
    std::future::poll_fn(|context| {
        if shutdown.poll_complete(context) {
            return Poll::Ready(true);
        }
        if sleep.as_mut().poll(context).is_ready() {
            return Poll::Ready(false);
        }
        Poll::Pending
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::{DispatchRoundSignal, DispatcherBackoffState};
    use jixia_domain_events::BackoffPolicy;
    use proptest::prelude::*;
    use proptest::test_runner::RngSeed;
    use std::sync::Mutex;
    use std::time::Duration;

    const PBT_SEED: u64 = 0x004a_4958_4941;
    const PBT_CASES: u32 = 1000;

    fn announce() {
        static ANNOUNCED: Mutex<bool> = Mutex::new(false);
        let mut announced = match ANNOUNCED.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !*announced {
            *announced = true;
            println!(
                "PBT property=pbt_wave4_dispatcher_three_path_independent_backoff seed=0x004a_4958_4941 ({PBT_SEED}) cases={PBT_CASES} iterations={PBT_CASES}"
            );
        }
    }

    fn expected_backoff(policy: &BackoffPolicy, streak: u32) -> Duration {
        Duration::from_millis(policy.delay_ms_for_attempt(streak.max(1)))
    }

    #[test]
    fn wave4_dispatcher_backoff_paths_are_independent() {
        let policy = match BackoffPolicy::new(5, 100, 1_000) {
            Ok(value) => value,
            Err(error) => panic!("valid policy rejected: {error}"),
        };
        let idle = Duration::from_millis(50);
        let mut state = DispatcherBackoffState::new();
        assert_eq!(
            state.on_dispatch_outcome(DispatchRoundSignal::ZeroProgressFailure, &policy, idle),
            Some(Duration::from_millis(100))
        );
        assert_eq!(state.dispatch_error_streak(), 1);
        assert_eq!(
            state.on_dispatch_outcome(DispatchRoundSignal::PartialProgress, &policy, idle),
            Some(idle)
        );
        assert_eq!(state.dispatch_error_streak(), 1);
        assert_eq!(
            state.on_dispatch_outcome(DispatchRoundSignal::FullSuccess, &policy, idle),
            None
        );
        assert_eq!(state.dispatch_error_streak(), 0);

        assert_eq!(
            state.on_clock_outcome(false, &policy),
            Some(Duration::from_millis(100))
        );
        assert_eq!(
            state.on_clock_outcome(false, &policy),
            Some(Duration::from_millis(200))
        );
        assert_eq!(
            state.on_dispatch_outcome(DispatchRoundSignal::FullSuccess, &policy, idle),
            None
        );
        assert_eq!(state.clock_error_streak(), 2);
        assert_eq!(state.on_clock_outcome(true, &policy), None);
        assert_eq!(state.clock_error_streak(), 0);

        assert_eq!(
            state.on_retention_outcome(false, &policy),
            Some(Duration::from_millis(100))
        );
        assert_eq!(
            state.on_retention_outcome(false, &policy),
            Some(Duration::from_millis(200))
        );
        assert_eq!(
            state.on_dispatch_outcome(DispatchRoundSignal::FullSuccess, &policy, idle),
            None
        );
        assert_eq!(state.retention_error_streak(), 2);
        assert_eq!(state.on_retention_outcome(true, &policy), None);
        assert_eq!(state.retention_error_streak(), 0);
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: PBT_CASES,
            rng_seed: RngSeed::Fixed(PBT_SEED),
            failure_persistence: None,
            ..ProptestConfig::default()
        })]
        #[test]
        fn pbt_wave4_dispatcher_three_path_independent_backoff(
            events in prop::collection::vec(0u8..7, 1..24),
            idle_ms in 50u64..=60_000,
            base_ms in 100u64..=60_000,
            max_raw_ms in 1_000u64..=86_400_000,
            max_attempts in 1u32..=20,
        ) {
            announce();
            let max_ms = max_raw_ms.max(base_ms);
            let policy = match BackoffPolicy::new(max_attempts, base_ms, max_ms) {
                Ok(value) => value,
                Err(error) => return Err(TestCaseError::fail(format!("invalid policy: {error}"))),
            };
            let idle = Duration::from_millis(idle_ms);
            let mut state = DispatcherBackoffState::new();
            for event in events {
                let previous_dispatch = state.dispatch_error_streak();
                let previous_clock = state.clock_error_streak();
                let previous_retention = state.retention_error_streak();
                match event {
                    0 => {
                        let delay = state.on_dispatch_outcome(DispatchRoundSignal::FullSuccess, &policy, idle);
                        prop_assert!(delay.is_none());
                        prop_assert_eq!(state.dispatch_error_streak(), 0);
                        prop_assert_eq!(state.clock_error_streak(), previous_clock);
                        prop_assert_eq!(state.retention_error_streak(), previous_retention);
                    }
                    1 => {
                        let delay = state.on_dispatch_outcome(DispatchRoundSignal::PartialProgress, &policy, idle);
                        prop_assert_eq!(delay, Some(expected_backoff(&policy, 1).min(idle)));
                        prop_assert_eq!(state.dispatch_error_streak(), previous_dispatch);
                        prop_assert_eq!(state.clock_error_streak(), previous_clock);
                        prop_assert_eq!(state.retention_error_streak(), previous_retention);
                    }
                    2 => {
                        let delay = state.on_dispatch_outcome(DispatchRoundSignal::ZeroProgressFailure, &policy, idle);
                        let next_streak = previous_dispatch.saturating_add(1);
                        prop_assert_eq!(state.dispatch_error_streak(), next_streak);
                        prop_assert_eq!(delay, Some(expected_backoff(&policy, next_streak)));
                        prop_assert_eq!(state.clock_error_streak(), previous_clock);
                        prop_assert_eq!(state.retention_error_streak(), previous_retention);
                    }
                    3 => {
                        let delay = state.on_clock_outcome(true, &policy);
                        prop_assert!(delay.is_none());
                        prop_assert_eq!(state.dispatch_error_streak(), previous_dispatch);
                        prop_assert_eq!(state.clock_error_streak(), 0);
                        prop_assert_eq!(state.retention_error_streak(), previous_retention);
                    }
                    4 => {
                        let delay = state.on_clock_outcome(false, &policy);
                        let next_streak = previous_clock.saturating_add(1);
                        prop_assert_eq!(state.clock_error_streak(), next_streak);
                        prop_assert_eq!(delay, Some(expected_backoff(&policy, next_streak)));
                        prop_assert_eq!(state.dispatch_error_streak(), previous_dispatch);
                        prop_assert_eq!(state.retention_error_streak(), previous_retention);
                    }
                    5 => {
                        let delay = state.on_retention_outcome(true, &policy);
                        prop_assert!(delay.is_none());
                        prop_assert_eq!(state.dispatch_error_streak(), previous_dispatch);
                        prop_assert_eq!(state.clock_error_streak(), previous_clock);
                        prop_assert_eq!(state.retention_error_streak(), 0);
                    }
                    _ => {
                        let delay = state.on_retention_outcome(false, &policy);
                        let next_streak = previous_retention.saturating_add(1);
                        prop_assert_eq!(state.retention_error_streak(), next_streak);
                        prop_assert_eq!(delay, Some(expected_backoff(&policy, next_streak)));
                        prop_assert_eq!(state.dispatch_error_streak(), previous_dispatch);
                        prop_assert_eq!(state.clock_error_streak(), previous_clock);
                    }
                }
            }
        }
    }
}

use crate::{KernelError, PgTenantTx};
use jixia_contracts::{ErrorCode, EventId};
use jixia_domain_events::ConsumerName;

pub async fn try_claim_consumer_receipt(
    tx: &mut PgTenantTx<'_>,
    consumer_name: &str,
    event_id: EventId,
) -> Result<bool, KernelError> {
    let consumer = ConsumerName::parse(consumer_name).map_err(|_| KernelError::Request {
        code: ErrorCode::ValidationFailed,
        detail: "invalid consumer name",
    })?;
    let tenant_id = tx.tenant_id();
    let result = sqlx::query(
        "INSERT INTO runtime.outbox_consumer_receipts (tenant_id, consumer_name, event_id) \
         VALUES ($1, $2, $3) \
         ON CONFLICT (tenant_id, consumer_name, event_id) DO NOTHING",
    )
    .bind(tenant_id.as_uuid())
    .bind(consumer.as_str())
    .bind(event_id.as_uuid())
    .execute(tx.executor())
    .await?;
    Ok(result.rows_affected() == 1)
}

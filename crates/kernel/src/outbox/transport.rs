use jixia_contracts::EventEnvelope;
use std::future::Future;
use std::pin::Pin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryError {
    Retryable { reason: &'static str },
    Permanent { reason: &'static str },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryReceipt {
    pub accepted: bool,
}

pub trait EventTransport: Send + Sync {
    fn deliver<'a>(
        &'a self,
        envelope: &'a EventEnvelope,
    ) -> Pin<Box<dyn Future<Output = Result<DeliveryReceipt, DeliveryError>> + Send + 'a>>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct TracingTransport;

impl TracingTransport {
    pub const fn new() -> Self {
        Self
    }
}

impl EventTransport for TracingTransport {
    fn deliver<'a>(
        &'a self,
        envelope: &'a EventEnvelope,
    ) -> Pin<Box<dyn Future<Output = Result<DeliveryReceipt, DeliveryError>> + Send + 'a>> {
        Box::pin(async move {
            let causation_id = envelope
                .causation_id
                .map(|value| value.to_string())
                .unwrap_or_default();
            tracing::info!(
                event_id = %envelope.event_id,
                event_type = envelope.event_type.as_str(),
                event_version = envelope.event_version,
                tenant_id = %envelope.tenant_id,
                correlation_id = %envelope.correlation_id,
                causation_id = %causation_id,
                hop_count = envelope.hop_count,
                occurred_at = %envelope.occurred_at,
                "outbox_event_transport_delivery"
            );
            Ok(DeliveryReceipt { accepted: true })
        })
    }
}

use jixia_contracts::{ApprovalStatus, AuditDecision, ResourceId, UtcTimestamp};
use thiserror::Error;

pub const REASON_ALLOW: &str = "authz.allow";
pub const REASON_REQUIRE_APPROVAL: &str = "authz.require_approval";
pub const REASON_PRINCIPAL_NOT_ACTIVE: &str = "authz.principal_not_active";
pub const REASON_SPACE_DELETED: &str = "authz.space_deleted";
pub const REASON_EXPLICIT_DENY: &str = "authz.explicit_deny";
pub const REASON_CAPABILITY_NOT_GRANTED: &str = "authz.capability_not_granted";
pub const RESOURCE_KIND_RESOURCE: &str = "resource";
pub const RESOURCE_KIND_AUTHORIZATION: &str = "authorization";
pub const RESOURCE_KIND_DELEGATION_GRANT: &str = "delegation_grant";
pub const RESOURCE_KIND_APPROVAL_REQUEST: &str = "approval_request";
pub const AUDIT_RETENTION_DAYS: i64 = 365;
pub const MIN_ARCHIVE_BATCH_SIZE: u32 = 1;
pub const MAX_ARCHIVE_BATCH_SIZE: u32 = 5000;
pub const DEFAULT_ARCHIVE_BATCH_SIZE: u32 = 1000;
pub const ARCHIVE_MANIFEST_VERSION: u32 = 1;
pub const AUDIT_RETENTION_PURGED_ACTION: &str = "audit.retention.purged";
pub const AUDIT_RETENTION_RESOURCE_KIND: &str = "audit_log";
pub const AUDIT_RETENTION_PURGED_REASON: &str = "maintenance.audit_retention_purged";

const NANOS_PER_SECOND: i128 = 1_000_000_000;
const SECONDS_PER_DAY: i128 = 86_400;
const LOWER_HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AuditError {
    #[error("unknown audit decision: {0}")]
    UnknownAuditDecision(String),
    #[error("unknown approval status: {0}")]
    UnknownApprovalStatus(String),
    #[error("audit projection requires a valid resource identifier for resource rows")]
    InvalidResourceIdentifier,
    #[error("kernel boundary error: {0}")]
    Boundary(#[from] jixia_kernel_boundary::BoundaryError),
    #[error("audit retention cutoff must be at least 365 days in the past")]
    CutoffTooRecent,
    #[error("invalid audit archive batch: {0}")]
    InvalidArchiveBatch(&'static str),
    #[error("audit archive purge conservation violated")]
    PurgeConservationViolated,
    #[error("audit archive cursor is not strictly monotonic")]
    NonMonotonicArchiveCursor,
}

impl AuditError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnknownAuditDecision(_)
            | Self::UnknownApprovalStatus(_)
            | Self::InvalidResourceIdentifier
            | Self::Boundary(_)
            | Self::CutoffTooRecent
            | Self::InvalidArchiveBatch(_)
            | Self::PurgeConservationViolated
            | Self::NonMonotonicArchiveCursor => "INTERNAL_ERROR",
        }
    }
}

pub fn parse_audit_decision(raw: &str) -> Result<AuditDecision, AuditError> {
    match raw {
        "allow" => Ok(AuditDecision::Allow),
        "deny" => Ok(AuditDecision::Deny),
        "require_approval" => Ok(AuditDecision::RequireApproval),
        other => Err(AuditError::UnknownAuditDecision(other.to_owned())),
    }
}

pub const fn audit_decision_as_str(decision: AuditDecision) -> &'static str {
    match decision {
        AuditDecision::Allow => "allow",
        AuditDecision::Deny => "deny",
        AuditDecision::RequireApproval => "require_approval",
    }
}

pub fn parse_approval_status(raw: &str) -> Result<ApprovalStatus, AuditError> {
    match raw {
        "pending" => Ok(ApprovalStatus::Pending),
        "approved" => Ok(ApprovalStatus::Approved),
        "rejected" => Ok(ApprovalStatus::Rejected),
        "expired" => Ok(ApprovalStatus::Expired),
        other => Err(AuditError::UnknownApprovalStatus(other.to_owned())),
    }
}

pub const fn approval_status_as_str(status: ApprovalStatus) -> &'static str {
    match status {
        ApprovalStatus::Pending => "pending",
        ApprovalStatus::Approved => "approved",
        ApprovalStatus::Rejected => "rejected",
        ApprovalStatus::Expired => "expired",
    }
}

/// W2-D1A locked projection: `core.audit_logs.resource_id` only maps to the
/// typed `ResourceId` DTO when `resource_kind == "resource"`.
pub fn project_resource_id(
    resource_kind: &str,
    resource_uuid_text: Option<&str>,
) -> Result<Option<ResourceId>, AuditError> {
    if resource_kind != RESOURCE_KIND_RESOURCE {
        return Ok(None);
    }
    match resource_uuid_text {
        None => Ok(None),
        Some(raw) => ResourceId::parse(&format!("res_{raw}"))
            .map(Some)
            .map_err(|_| AuditError::InvalidResourceIdentifier),
    }
}

fn timestamp_nanoseconds(timestamp: UtcTimestamp) -> i128 {
    timestamp.as_jiff().as_nanosecond()
}

pub fn validate_audit_retention_cutoff(
    cutoff: UtcTimestamp,
    now: UtcTimestamp,
) -> Result<(), AuditError> {
    let floor_nanos = timestamp_nanoseconds(now)
        .checked_sub(
            i128::from(AUDIT_RETENTION_DAYS)
                .saturating_mul(SECONDS_PER_DAY)
                .saturating_mul(NANOS_PER_SECOND),
        )
        .ok_or(AuditError::CutoffTooRecent)?;
    if timestamp_nanoseconds(cutoff) <= floor_nanos {
        Ok(())
    } else {
        Err(AuditError::CutoffTooRecent)
    }
}

pub fn validate_archive_batch_limit(limit: u32) -> Result<(), AuditError> {
    if (MIN_ARCHIVE_BATCH_SIZE..=MAX_ARCHIVE_BATCH_SIZE).contains(&limit) {
        Ok(())
    } else {
        Err(AuditError::InvalidArchiveBatch(
            "batch size must be between 1 and 5000",
        ))
    }
}

pub fn validate_archive_batch_bounds(
    row_count: u64,
    min_occurred_at: UtcTimestamp,
    min_audit_id: &str,
    max_occurred_at: UtcTimestamp,
    max_audit_id: &str,
    cutoff: UtcTimestamp,
) -> Result<(), AuditError> {
    if row_count == 0 {
        return Err(AuditError::InvalidArchiveBatch(
            "row count must be positive",
        ));
    }
    let min_key = (timestamp_nanoseconds(min_occurred_at), min_audit_id);
    let max_key = (timestamp_nanoseconds(max_occurred_at), max_audit_id);
    if min_key > max_key {
        return Err(AuditError::InvalidArchiveBatch(
            "minimum batch cursor must not exceed maximum batch cursor",
        ));
    }
    if timestamp_nanoseconds(max_occurred_at) >= timestamp_nanoseconds(cutoff) {
        return Err(AuditError::InvalidArchiveBatch(
            "batch rows must be strictly older than the cutoff",
        ));
    }
    Ok(())
}

pub fn validate_archive_cursor_monotonic(
    previous: Option<(UtcTimestamp, &str)>,
    next: (UtcTimestamp, &str),
) -> Result<(), AuditError> {
    if let Some((previous_occurred_at, previous_id)) = previous {
        let previous_key = (timestamp_nanoseconds(previous_occurred_at), previous_id);
        let next_key = (timestamp_nanoseconds(next.0), next.1);
        if next_key <= previous_key {
            return Err(AuditError::NonMonotonicArchiveCursor);
        }
    }
    Ok(())
}

pub fn validate_archive_sha256_hex(raw: &str) -> Result<(), AuditError> {
    let bytes = raw.as_bytes();
    if bytes.len() != 64
        || !bytes
            .iter()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
    {
        return Err(AuditError::InvalidArchiveBatch(
            "sha256 must be 64 lowercase hexadecimal characters",
        ));
    }
    Ok(())
}

pub fn validate_archive_uri(raw: &str) -> Result<(), AuditError> {
    let length = raw.chars().count();
    if (1..=1024).contains(&length) {
        Ok(())
    } else {
        Err(AuditError::InvalidArchiveBatch(
            "archive uri length must be between 1 and 1024 characters",
        ))
    }
}

pub fn validate_archive_purge_conservation(
    purged_rows: u64,
    deleted_rows: u64,
    row_count: u64,
) -> Result<u64, AuditError> {
    let total = purged_rows
        .checked_add(deleted_rows)
        .ok_or(AuditError::PurgeConservationViolated)?;
    if total > row_count {
        return Err(AuditError::PurgeConservationViolated);
    }
    Ok(total)
}

pub fn archive_jsonl_file_name(tenant_external_id: &str, batch_id: &str) -> String {
    format!("{tenant_external_id}-{batch_id}.jsonl")
}

pub fn archive_manifest_file_name(tenant_external_id: &str, batch_id: &str) -> String {
    format!("{tenant_external_id}-{batch_id}.manifest.json")
}

pub struct AuditArchiveRecord<'a> {
    pub id: &'a str,
    pub tenant_id: &'a str,
    pub occurred_at: UtcTimestamp,
    pub actor_principal_id: Option<&'a str>,
    pub delegated_by_principal_id: Option<&'a str>,
    pub action: &'a str,
    pub resource_kind: &'a str,
    pub resource_id: Option<&'a str>,
    pub decision: &'a str,
    pub reason_code: &'a str,
    pub correlation_id: &'a str,
    pub event_id: Option<&'a str>,
}

pub struct AuditArchiveManifest<'a> {
    pub batch_id: &'a str,
    pub tenant_id: &'a str,
    pub cutoff_occurred_at: UtcTimestamp,
    pub row_count: u64,
    pub min_occurred_at: UtcTimestamp,
    pub min_audit_id: &'a str,
    pub max_occurred_at: UtcTimestamp,
    pub max_audit_id: &'a str,
    pub sha256_hex: &'a str,
    pub archive_uri: &'a str,
}

fn push_json_string(output: &mut String, raw: &str) {
    output.push('"');
    for character in raw.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                let value = control as u32;
                output.push_str("\\u00");
                output.push(LOWER_HEX_DIGITS[((value >> 4) & 0x0f) as usize] as char);
                output.push(LOWER_HEX_DIGITS[(value & 0x0f) as usize] as char);
            }
            other => output.push(other),
        }
    }
    output.push('"');
}

fn push_optional_json_string(output: &mut String, raw: Option<&str>) {
    match raw {
        Some(value) => push_json_string(output, value),
        None => output.push_str("null"),
    }
}

pub fn format_archive_jsonl_line(record: &AuditArchiveRecord<'_>) -> String {
    let mut output = String::with_capacity(256);
    output.push_str("{\"id\":");
    push_json_string(&mut output, record.id);
    output.push_str(",\"tenant_id\":");
    push_json_string(&mut output, record.tenant_id);
    output.push_str(",\"occurred_at\":");
    push_json_string(&mut output, &record.occurred_at.to_canonical_string());
    output.push_str(",\"actor_principal_id\":");
    push_optional_json_string(&mut output, record.actor_principal_id);
    output.push_str(",\"delegated_by_principal_id\":");
    push_optional_json_string(&mut output, record.delegated_by_principal_id);
    output.push_str(",\"action\":");
    push_json_string(&mut output, record.action);
    output.push_str(",\"resource_kind\":");
    push_json_string(&mut output, record.resource_kind);
    output.push_str(",\"resource_id\":");
    push_optional_json_string(&mut output, record.resource_id);
    output.push_str(",\"decision\":");
    push_json_string(&mut output, record.decision);
    output.push_str(",\"reason_code\":");
    push_json_string(&mut output, record.reason_code);
    output.push_str(",\"correlation_id\":");
    push_json_string(&mut output, record.correlation_id);
    output.push_str(",\"event_id\":");
    push_optional_json_string(&mut output, record.event_id);
    output.push('}');
    output
}

pub fn format_archive_manifest_json(manifest: &AuditArchiveManifest<'_>) -> String {
    let mut output = String::with_capacity(320);
    output.push_str("{\"manifest_version\":");
    output.push_str(&ARCHIVE_MANIFEST_VERSION.to_string());
    output.push_str(",\"batch_id\":");
    push_json_string(&mut output, manifest.batch_id);
    output.push_str(",\"tenant_id\":");
    push_json_string(&mut output, manifest.tenant_id);
    output.push_str(",\"cutoff_occurred_at\":");
    push_json_string(
        &mut output,
        &manifest.cutoff_occurred_at.to_canonical_string(),
    );
    output.push_str(",\"row_count\":");
    output.push_str(&manifest.row_count.to_string());
    output.push_str(",\"min_occurred_at\":");
    push_json_string(&mut output, &manifest.min_occurred_at.to_canonical_string());
    output.push_str(",\"min_audit_id\":");
    push_json_string(&mut output, manifest.min_audit_id);
    output.push_str(",\"max_occurred_at\":");
    push_json_string(&mut output, &manifest.max_occurred_at.to_canonical_string());
    output.push_str(",\"max_audit_id\":");
    push_json_string(&mut output, manifest.max_audit_id);
    output.push_str(",\"sha256_hex\":");
    push_json_string(&mut output, manifest.sha256_hex);
    output.push_str(",\"archive_uri\":");
    push_json_string(&mut output, manifest.archive_uri);
    output.push('}');
    output
}

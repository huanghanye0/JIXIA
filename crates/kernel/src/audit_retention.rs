use crate::KernelError;
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{TenantId, UtcTimestamp};
use jixia_domain_audit::{
    archive_jsonl_file_name, archive_manifest_file_name, format_archive_jsonl_line,
    format_archive_manifest_json, validate_archive_batch_bounds, validate_archive_batch_limit,
    validate_archive_cursor_monotonic, validate_archive_purge_conservation,
    validate_archive_sha256_hex, validate_archive_uri, validate_audit_retention_cutoff,
    AuditArchiveManifest, AuditArchiveRecord, ARCHIVE_MANIFEST_VERSION, DEFAULT_ARCHIVE_BATCH_SIZE,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::postgres::{PgConnectOptions, PgConnection, PgRow};
use sqlx::{ConnectOptions, Connection, Row};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use uuid::Uuid;

const LOWER_HEX: &[u8; 16] = b"0123456789abcdef";
const RECORD_KEYS: [&str; 12] = [
    "id",
    "tenant_id",
    "occurred_at",
    "actor_principal_id",
    "delegated_by_principal_id",
    "action",
    "resource_kind",
    "resource_id",
    "decision",
    "reason_code",
    "correlation_id",
    "event_id",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRetentionOptions {
    pub export_dir: PathBuf,
    pub batch_size: u32,
    pub cutoff: Option<UtcTimestamp>,
    pub dry_run: bool,
}

impl AuditRetentionOptions {
    pub fn new(export_dir: PathBuf) -> Self {
        Self {
            export_dir,
            batch_size: DEFAULT_ARCHIVE_BATCH_SIZE,
            cutoff: None,
            dry_run: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TenantRetentionSummary {
    pub tenant_id: String,
    pub expired_rows: u64,
    pub pending_exported_batches: u64,
    pub pending_purge_rows: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuditRetentionReport {
    pub dry_run: bool,
    pub cutoff: String,
    pub batch_size: u32,
    pub tenants: Vec<TenantRetentionSummary>,
    pub recovered_batches: u64,
    pub exported_batches: u64,
    pub exported_rows: u64,
    pub purged_batches: u64,
    pub purged_rows: u64,
}

#[derive(Debug, Clone)]
struct ArchiveBatchRow {
    batch_id: Uuid,
    tenant_id: Uuid,
    cutoff_occurred_at: UtcTimestamp,
    row_count: u64,
    min_occurred_at: UtcTimestamp,
    min_audit_id: Uuid,
    max_occurred_at: UtcTimestamp,
    max_audit_id: Uuid,
    sha256_hex: String,
    archive_uri: String,
    purged_rows: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchiveManifestWire {
    manifest_version: u32,
    batch_id: String,
    tenant_id: String,
    cutoff_occurred_at: String,
    row_count: u64,
    min_occurred_at: String,
    min_audit_id: String,
    max_occurred_at: String,
    max_audit_id: String,
    sha256_hex: String,
    archive_uri: String,
}

pub struct AuditRetentionMaintenance {
    connection: PgConnection,
}

impl AuditRetentionMaintenance {
    pub async fn connect(database_url: &str) -> Result<Self, KernelError> {
        let options = PgConnectOptions::from_str(database_url)
            .map_err(|_| {
                KernelError::AuditArchive("invalid audit maintenance database URL".to_owned())
            })?
            // SQLx disables both regular and slow statement logging on this privileged connection.
            .disable_statement_logging();
        let mut connection = options.connect().await.map_err(|error| {
            KernelError::AuditArchive(format!("audit maintenance connection failed: {error}"))
        })?;
        let role_row: (String, bool, bool) = sqlx::query_as(
            "SELECT r.rolname::text, r.rolsuper, r.rolbypassrls \
             FROM pg_roles AS r \
             WHERE r.rolname = current_user",
        )
        .fetch_one(&mut connection)
        .await?;
        let (role, superuser, bypass_rls) = role_row;
        if role == "jixia_app" || (!superuser && !bypass_rls) {
            let _ = connection.close().await;
            return Err(KernelError::RolePolicyViolation {
                detail: format!("audit maintenance must use a privileged role, found {role}"),
            });
        }
        Ok(Self { connection })
    }

    pub async fn close(self) -> Result<(), KernelError> {
        self.connection.close().await?;
        Ok(())
    }

    pub async fn run(
        &mut self,
        options: &AuditRetentionOptions,
    ) -> Result<AuditRetentionReport, KernelError> {
        validate_options(options)?;
        let cutoff = self.resolve_cutoff(options.cutoff).await?;
        let tenants = self.collect_tenant_summaries(cutoff).await?;
        if options.dry_run {
            return Ok(AuditRetentionReport {
                dry_run: true,
                cutoff: cutoff.to_canonical_string(),
                batch_size: options.batch_size,
                tenants,
                recovered_batches: 0,
                exported_batches: 0,
                exported_rows: 0,
                purged_batches: 0,
                purged_rows: 0,
            });
        }
        ensure_export_directory(&options.export_dir)?;
        let mut report = AuditRetentionReport {
            dry_run: false,
            cutoff: cutoff.to_canonical_string(),
            batch_size: options.batch_size,
            tenants,
            recovered_batches: 0,
            exported_batches: 0,
            exported_rows: 0,
            purged_batches: 0,
            purged_rows: 0,
        };

        let pending_batches = self.list_exported_batches().await?;
        for batch in pending_batches {
            self.verify_batch_files(&options.export_dir, &batch)?;
            let purged = self.purge_batch(&batch, options.batch_size).await?;
            report.recovered_batches = report.recovered_batches.saturating_add(1);
            report.purged_batches = report.purged_batches.saturating_add(1);
            report.purged_rows = report.purged_rows.saturating_add(purged);
        }

        let tenant_ids = self.expired_tenant_ids(cutoff).await?;
        for tenant_id in tenant_ids {
            let batch = self
                .export_tenant_batch(tenant_id, cutoff, options.batch_size, &options.export_dir)
                .await?;
            let Some(batch) = batch else {
                continue;
            };
            let persisted = self.fetch_batch(batch.batch_id).await?.ok_or_else(|| {
                KernelError::AuditArchive(
                    "registered audit archive batch disappeared before verification".to_owned(),
                )
            })?;
            self.verify_batch_files(&options.export_dir, &persisted)?;
            report.exported_batches = report.exported_batches.saturating_add(1);
            report.exported_rows = report.exported_rows.saturating_add(persisted.row_count);
            let purged = self.purge_batch(&persisted, options.batch_size).await?;
            report.purged_batches = report.purged_batches.saturating_add(1);
            report.purged_rows = report.purged_rows.saturating_add(purged);
        }
        Ok(report)
    }

    pub async fn export_only(
        &mut self,
        options: &AuditRetentionOptions,
    ) -> Result<AuditRetentionReport, KernelError> {
        validate_options(options)?;
        let cutoff = self.resolve_cutoff(options.cutoff).await?;
        let tenants = self.collect_tenant_summaries(cutoff).await?;
        let mut report = AuditRetentionReport {
            dry_run: options.dry_run,
            cutoff: cutoff.to_canonical_string(),
            batch_size: options.batch_size,
            tenants,
            recovered_batches: 0,
            exported_batches: 0,
            exported_rows: 0,
            purged_batches: 0,
            purged_rows: 0,
        };
        if options.dry_run {
            return Ok(report);
        }
        ensure_export_directory(&options.export_dir)?;
        let tenant_ids = self.expired_tenant_ids(cutoff).await?;
        for tenant_id in tenant_ids {
            let batch = self
                .export_tenant_batch(tenant_id, cutoff, options.batch_size, &options.export_dir)
                .await?;
            if let Some(batch) = batch {
                report.exported_batches = report.exported_batches.saturating_add(1);
                report.exported_rows = report.exported_rows.saturating_add(batch.row_count);
            }
        }
        Ok(report)
    }

    async fn resolve_cutoff(
        &mut self,
        requested: Option<UtcTimestamp>,
    ) -> Result<UtcTimestamp, KernelError> {
        let row: (SqlTimestamp, SqlTimestamp) =
            sqlx::query_as("SELECT pg_catalog.now(), pg_catalog.now() - interval '365 days'")
                .fetch_one(&mut self.connection)
                .await?;
        let now = UtcTimestamp::from_jiff(row.0.to_jiff());
        let default_cutoff = UtcTimestamp::from_jiff(row.1.to_jiff());
        let cutoff = requested.unwrap_or(default_cutoff);
        validate_audit_retention_cutoff(cutoff, now).map_err(audit_error)?;
        Ok(cutoff)
    }

    async fn collect_tenant_summaries(
        &mut self,
        cutoff: UtcTimestamp,
    ) -> Result<Vec<TenantRetentionSummary>, KernelError> {
        let mut tenants: BTreeMap<Uuid, TenantId> = BTreeMap::new();
        let expired_rows: Vec<(String,)> = sqlx::query_as(
            "SELECT tenant_id::text FROM runtime.audit_retention_tenants($1::timestamptz)",
        )
        .bind(SqlTimestamp::from(cutoff.as_jiff()))
        .fetch_all(&mut self.connection)
        .await?;
        for (tenant_text,) in expired_rows {
            let uuid = parse_uuid(&tenant_text)?;
            let tenant_id = TenantId::parse(&format!("tnt_{tenant_text}")).map_err(|_| {
                KernelError::AuditArchive("invalid tenant identifier in database".to_owned())
            })?;
            tenants.insert(uuid, tenant_id);
        }
        let exported_rows: Vec<(String,)> = sqlx::query_as(
            "SELECT DISTINCT tenant_id::text FROM runtime.audit_archive_batches \
             WHERE status = 'exported' ORDER BY tenant_id::text",
        )
        .fetch_all(&mut self.connection)
        .await?;
        for (tenant_text,) in exported_rows {
            let uuid = parse_uuid(&tenant_text)?;
            let tenant_id = TenantId::parse(&format!("tnt_{tenant_text}")).map_err(|_| {
                KernelError::AuditArchive("invalid tenant identifier in database".to_owned())
            })?;
            tenants.insert(uuid, tenant_id);
        }
        let mut summaries = Vec::with_capacity(tenants.len());
        for (uuid, tenant_id) in tenants {
            let expired_count: i64 = sqlx::query_scalar(
                "SELECT count(*)::bigint FROM core.audit_logs \
                 WHERE tenant_id = $1::core.jixia_uuidv7 AND occurred_at < $2::timestamptz",
            )
            .bind(uuid)
            .bind(SqlTimestamp::from(cutoff.as_jiff()))
            .fetch_one(&mut self.connection)
            .await?;
            let pending_counts: (i64, i64) = sqlx::query_as(
                "SELECT count(*)::bigint, \
                        coalesce(sum(row_count - purged_rows), 0)::bigint \
                 FROM runtime.audit_archive_batches \
                 WHERE tenant_id = $1::core.jixia_uuidv7 AND status = 'exported'",
            )
            .bind(uuid)
            .fetch_one(&mut self.connection)
            .await?;
            summaries.push(TenantRetentionSummary {
                tenant_id: tenant_id.to_external(),
                expired_rows: positive_u64(expired_count, "expired audit row count")?,
                pending_exported_batches: positive_u64(
                    pending_counts.0,
                    "pending audit archive batch count",
                )?,
                pending_purge_rows: positive_u64(
                    pending_counts.1,
                    "pending audit purge row count",
                )?,
            });
        }
        Ok(summaries)
    }

    async fn expired_tenant_ids(
        &mut self,
        cutoff: UtcTimestamp,
    ) -> Result<Vec<TenantId>, KernelError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT tenant_id::text FROM runtime.audit_retention_tenants($1::timestamptz) \
             ORDER BY tenant_id ASC",
        )
        .bind(SqlTimestamp::from(cutoff.as_jiff()))
        .fetch_all(&mut self.connection)
        .await?;
        let mut tenants = Vec::with_capacity(rows.len());
        for (tenant_text,) in rows {
            tenants.push(TenantId::parse(&format!("tnt_{tenant_text}")).map_err(|_| {
                KernelError::AuditArchive("invalid tenant identifier in database".to_owned())
            })?);
        }
        Ok(tenants)
    }

    async fn list_exported_batches(&mut self) -> Result<Vec<ArchiveBatchRow>, KernelError> {
        let rows = sqlx::query(
            "SELECT id::text AS batch_id_text, tenant_id::text AS tenant_id_text, \
                    cutoff_occurred_at, row_count, min_occurred_at, min_audit_id::text AS min_audit_id_text, \
                    max_occurred_at, max_audit_id::text AS max_audit_id_text, \
                    sha256_hex, archive_uri, purged_rows \
             FROM runtime.audit_archive_batches \
             WHERE status = 'exported' \
             ORDER BY exported_at ASC, id ASC",
        )
        .fetch_all(&mut self.connection)
        .await?;
        let mut batches = Vec::with_capacity(rows.len());
        for row in &rows {
            batches.push(decode_batch_row(row)?);
        }
        Ok(batches)
    }

    async fn fetch_batch(
        &mut self,
        batch_id: Uuid,
    ) -> Result<Option<ArchiveBatchRow>, KernelError> {
        let row = sqlx::query(
            "SELECT id::text AS batch_id_text, tenant_id::text AS tenant_id_text, \
                    cutoff_occurred_at, row_count, min_occurred_at, min_audit_id::text AS min_audit_id_text, \
                    max_occurred_at, max_audit_id::text AS max_audit_id_text, \
                    sha256_hex, archive_uri, purged_rows \
             FROM runtime.audit_archive_batches \
             WHERE id = $1::core.jixia_uuidv7",
        )
        .bind(batch_id)
        .fetch_optional(&mut self.connection)
        .await?;
        match row {
            Some(row) => Ok(Some(decode_batch_row(&row)?)),
            None => Ok(None),
        }
    }

    async fn export_tenant_batch(
        &mut self,
        tenant_id: TenantId,
        cutoff: UtcTimestamp,
        batch_size: u32,
        export_dir: &Path,
    ) -> Result<Option<ArchiveBatchRow>, KernelError> {
        let batch_id = Uuid::now_v7();
        let tenant_raw = tenant_id.as_uuid().to_string();
        let tenant_external = tenant_id.to_external();
        let temp_nonce = Uuid::now_v7();
        let temp_jsonl = export_dir.join(format!(".jixia-audit-{temp_nonce}.jsonl.tmp"));
        let temp_manifest = export_dir.join(format!(".jixia-audit-{temp_nonce}.manifest.tmp"));

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_jsonl)
            .map_err(|error| io_failure("create temporary audit archive file", error))?;
        let mut hasher = Sha256::new();
        let mut row_count: u64 = 0;
        let mut min_cursor: Option<(UtcTimestamp, Uuid, String)> = None;
        let mut max_cursor: Option<(UtcTimestamp, Uuid, String)> = None;
        let mut previous_cursor: Option<(UtcTimestamp, Uuid)> = None;

        let export_outcome: Result<(), KernelError> = async {
            loop {
                let after_timestamp = previous_cursor
                    .as_ref()
                    .map(|(timestamp, _)| SqlTimestamp::from(timestamp.as_jiff()));
                let after_id = previous_cursor.as_ref().map(|(_, id)| *id);
                let rows = sqlx::query(
                    "SELECT id::text AS id_text, tenant_id::text AS tenant_id_text, occurred_at, \
                            actor_principal_id::text AS actor_principal_id_text, \
                            delegated_by_principal_id::text AS delegated_by_principal_id_text, \
                            action, resource_kind, resource_id::text AS resource_id_text, \
                            decision, reason_code, correlation_id::text AS correlation_id_text, \
                            event_id::text AS event_id_text \
                     FROM runtime.export_expired_audit_batch( \
                       $1::core.jixia_uuidv7, $2::timestamptz, $3::timestamptz, \
                       $4::core.jixia_uuidv7, $5::integer)",
                )
                .bind(tenant_id.as_uuid())
                .bind(SqlTimestamp::from(cutoff.as_jiff()))
                .bind(after_timestamp)
                .bind(after_id)
                .bind(i32::try_from(batch_size).map_err(|_| {
                    KernelError::AuditArchive("audit archive batch size out of range".to_owned())
                })?)
                .fetch_all(&mut self.connection)
                .await?;
                if rows.is_empty() {
                    break;
                }
                for row in &rows {
                    let id_text: String = row.try_get("id_text")?;
                    let id = parse_uuid(&id_text)?;
                    let occurred_at_raw: SqlTimestamp = row.try_get("occurred_at")?;
                    let occurred_at = UtcTimestamp::from_jiff(occurred_at_raw.to_jiff());
                    let previous_text = previous_cursor
                        .as_ref()
                        .map(|(timestamp, previous_id)| (*timestamp, previous_id.to_string()));
                    validate_archive_cursor_monotonic(
                        previous_text
                            .as_ref()
                            .map(|(timestamp, previous_text)| (*timestamp, previous_text.as_str())),
                        (occurred_at, id_text.as_str()),
                    )
                    .map_err(audit_error)?;
                    let tenant_text: String = row.try_get("tenant_id_text")?;
                    let actor_text: Option<String> = row.try_get("actor_principal_id_text")?;
                    let delegated_text: Option<String> =
                        row.try_get("delegated_by_principal_id_text")?;
                    let action: String = row.try_get("action")?;
                    let resource_kind: String = row.try_get("resource_kind")?;
                    let resource_text: Option<String> = row.try_get("resource_id_text")?;
                    let decision: String = row.try_get("decision")?;
                    let reason_code: String = row.try_get("reason_code")?;
                    let correlation_text: String = row.try_get("correlation_id_text")?;
                    let event_text: Option<String> = row.try_get("event_id_text")?;
                    let record = AuditArchiveRecord {
                        id: &id_text,
                        tenant_id: &tenant_text,
                        occurred_at,
                        actor_principal_id: actor_text.as_deref(),
                        delegated_by_principal_id: delegated_text.as_deref(),
                        action: &action,
                        resource_kind: &resource_kind,
                        resource_id: resource_text.as_deref(),
                        decision: &decision,
                        reason_code: &reason_code,
                        correlation_id: &correlation_text,
                        event_id: event_text.as_deref(),
                    };
                    let line = format_archive_jsonl_line(&record);
                    file.write_all(line.as_bytes())
                        .map_err(|error| io_failure("write audit archive JSONL", error))?;
                    file.write_all(b"\n")
                        .map_err(|error| io_failure("write audit archive JSONL", error))?;
                    hasher.update(line.as_bytes());
                    hasher.update(b"\n");
                    row_count = row_count.checked_add(1).ok_or_else(|| {
                        KernelError::AuditArchive("audit archive row overflow".to_owned())
                    })?;
                    if min_cursor.is_none() {
                        min_cursor = Some((occurred_at, id, id_text.clone()));
                    }
                    max_cursor = Some((occurred_at, id, id_text.clone()));
                    previous_cursor = Some((occurred_at, id));
                }
                if rows.len() < batch_size as usize {
                    break;
                }
            }
            Ok(())
        }
        .await;

        if let Err(error) = export_outcome {
            drop(file);
            let _ = fs::remove_file(&temp_jsonl);
            return Err(error);
        }
        file.sync_all()
            .map_err(|error| io_failure("sync audit archive JSONL", error))?;
        drop(file);

        if row_count == 0 {
            let _ = fs::remove_file(&temp_jsonl);
            return Ok(None);
        }
        let (min_occurred_at, min_audit_id, min_audit_id_text) = min_cursor.ok_or_else(|| {
            KernelError::AuditArchive("audit archive export lost its first cursor".to_owned())
        })?;
        let (max_occurred_at, max_audit_id, max_audit_id_text) = max_cursor.ok_or_else(|| {
            KernelError::AuditArchive("audit archive export lost its last cursor".to_owned())
        })?;
        let sha256_hex = digest_hex(&hasher.finalize());
        validate_archive_sha256_hex(&sha256_hex).map_err(audit_error)?;
        validate_archive_batch_bounds(
            row_count,
            min_occurred_at,
            &min_audit_id_text,
            max_occurred_at,
            &max_audit_id_text,
            cutoff,
        )
        .map_err(audit_error)?;
        let jsonl_name = archive_jsonl_file_name(&tenant_external, &batch_id.to_string());
        let manifest_name = archive_manifest_file_name(&tenant_external, &batch_id.to_string());
        validate_archive_uri(&jsonl_name).map_err(audit_error)?;
        let final_jsonl = export_dir.join(&jsonl_name);
        let final_manifest = export_dir.join(&manifest_name);
        if final_jsonl.exists() || final_manifest.exists() {
            let _ = fs::remove_file(&temp_jsonl);
            return Err(KernelError::AuditArchive(
                "audit archive output file already exists".to_owned(),
            ));
        }
        fs::rename(&temp_jsonl, &final_jsonl)
            .map_err(|error| io_failure("rename audit archive JSONL", error))?;

        let manifest = AuditArchiveManifest {
            batch_id: &batch_id.to_string(),
            tenant_id: &tenant_raw,
            cutoff_occurred_at: cutoff,
            row_count,
            min_occurred_at,
            min_audit_id: &min_audit_id_text,
            max_occurred_at,
            max_audit_id: &max_audit_id_text,
            sha256_hex: &sha256_hex,
            archive_uri: &jsonl_name,
        };
        let manifest_json = format_archive_manifest_json(&manifest);
        let manifest_write = (|| -> Result<(), KernelError> {
            let mut manifest_file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_manifest)
                .map_err(|error| io_failure("create audit archive manifest", error))?;
            manifest_file
                .write_all(manifest_json.as_bytes())
                .map_err(|error| io_failure("write audit archive manifest", error))?;
            manifest_file
                .write_all(b"\n")
                .map_err(|error| io_failure("write audit archive manifest", error))?;
            manifest_file
                .sync_all()
                .map_err(|error| io_failure("sync audit archive manifest", error))?;
            drop(manifest_file);
            fs::rename(&temp_manifest, &final_manifest)
                .map_err(|error| io_failure("rename audit archive manifest", error))
        })();
        if let Err(error) = manifest_write {
            let _ = fs::remove_file(&temp_manifest);
            let _ = fs::remove_file(&final_jsonl);
            return Err(error);
        }
        let _ = sync_directory(export_dir);

        let mut tx = self.connection.begin().await?;
        let register_result: Result<String, KernelError> = sqlx::query_scalar(
            "SELECT runtime.register_audit_archive_batch( \
               $1::core.jixia_uuidv7, $2::core.jixia_uuidv7, $3::timestamptz, $4::bigint, \
               $5::timestamptz, $6::core.jixia_uuidv7, $7::timestamptz, $8::core.jixia_uuidv7, \
               $9::text, $10::text)::text",
        )
        .bind(batch_id)
        .bind(tenant_id.as_uuid())
        .bind(SqlTimestamp::from(cutoff.as_jiff()))
        .bind(i64::try_from(row_count).map_err(|_| {
            KernelError::AuditArchive("audit archive row count out of range".to_owned())
        })?)
        .bind(SqlTimestamp::from(min_occurred_at.as_jiff()))
        .bind(min_audit_id)
        .bind(SqlTimestamp::from(max_occurred_at.as_jiff()))
        .bind(max_audit_id)
        .bind(&sha256_hex)
        .bind(&jsonl_name)
        .fetch_one(&mut *tx)
        .await
        .map_err(KernelError::from);
        let registered_text = match register_result {
            Ok(value) => value,
            Err(error) => {
                let _ = tx.rollback().await;
                let _ = fs::remove_file(&final_jsonl);
                let _ = fs::remove_file(&final_manifest);
                return Err(error);
            }
        };
        let registered_id = match parse_uuid(&registered_text) {
            Ok(value) => value,
            Err(error) => {
                let _ = tx.rollback().await;
                let _ = fs::remove_file(&final_jsonl);
                let _ = fs::remove_file(&final_manifest);
                return Err(error);
            }
        };
        if registered_id != batch_id {
            let _ = tx.rollback().await;
            let _ = fs::remove_file(&final_jsonl);
            let _ = fs::remove_file(&final_manifest);
            return Err(KernelError::AuditArchive(
                "registered audit archive batch id differs from requested id".to_owned(),
            ));
        }
        if let Err(error) = tx.commit().await {
            let _ = fs::remove_file(&final_jsonl);
            let _ = fs::remove_file(&final_manifest);
            return Err(error.into());
        }
        Ok(Some(ArchiveBatchRow {
            batch_id,
            tenant_id: tenant_id.as_uuid(),
            cutoff_occurred_at: cutoff,
            row_count,
            min_occurred_at,
            min_audit_id,
            max_occurred_at,
            max_audit_id,
            sha256_hex,
            archive_uri: jsonl_name,
            purged_rows: 0,
        }))
    }

    fn verify_batch_files(
        &self,
        export_dir: &Path,
        batch: &ArchiveBatchRow,
    ) -> Result<(), KernelError> {
        let tenant_external = format!("tnt_{}", batch.tenant_id);
        let batch_id_text = batch.batch_id.to_string();
        let expected_jsonl = archive_jsonl_file_name(&tenant_external, &batch_id_text);
        let expected_manifest = archive_manifest_file_name(&tenant_external, &batch_id_text);
        if batch.archive_uri != expected_jsonl {
            return Err(KernelError::AuditArchive(
                "audit archive URI does not match the canonical batch file name".to_owned(),
            ));
        }
        let manifest_path = export_dir.join(&expected_manifest);
        let jsonl_path = export_dir.join(&expected_jsonl);
        let manifest_text = fs::read_to_string(&manifest_path).map_err(|error| {
            KernelError::AuditArchive(format!(
                "audit archive manifest file is unavailable: {error}"
            ))
        })?;
        let manifest: ArchiveManifestWire =
            serde_json::from_str(&manifest_text).map_err(|error| {
                KernelError::AuditArchive(format!(
                    "audit archive manifest is invalid JSON: {error}"
                ))
            })?;
        self.verify_manifest_fields(batch, &manifest, &expected_jsonl)?;

        let jsonl_bytes = fs::read(&jsonl_path).map_err(|error| {
            KernelError::AuditArchive(format!("audit archive JSONL file is unavailable: {error}"))
        })?;
        let computed_sha = digest_hex(&Sha256::digest(&jsonl_bytes));
        if computed_sha != batch.sha256_hex || computed_sha != manifest.sha256_hex {
            return Err(KernelError::AuditArchive(
                "audit archive SHA-256 mismatch during disk verification".to_owned(),
            ));
        }
        if jsonl_bytes.is_empty() || !jsonl_bytes.ends_with(b"\n") {
            return Err(KernelError::AuditArchive(
                "audit archive JSONL is empty or lacks a trailing newline".to_owned(),
            ));
        }
        let body = &jsonl_bytes[..jsonl_bytes.len() - 1];
        let mut line_count: u64 = 0;
        let mut first: Option<(String, UtcTimestamp)> = None;
        let mut last: Option<(String, UtcTimestamp)> = None;
        for line in body.split(|byte| *byte == b'\n') {
            if line.is_empty() {
                return Err(KernelError::AuditArchive(
                    "audit archive JSONL contains an empty line".to_owned(),
                ));
            }
            let value: serde_json::Value = serde_json::from_slice(line).map_err(|error| {
                KernelError::AuditArchive(format!(
                    "audit archive JSONL contains invalid JSON: {error}"
                ))
            })?;
            let object = value.as_object().ok_or_else(|| {
                KernelError::AuditArchive(
                    "audit archive JSONL entry must be a JSON object".to_owned(),
                )
            })?;
            if object.len() != RECORD_KEYS.len()
                || !RECORD_KEYS.iter().all(|key| object.contains_key(*key))
            {
                return Err(KernelError::AuditArchive(
                    "audit archive JSONL entry fields do not match the deterministic schema"
                        .to_owned(),
                ));
            }
            let id = object
                .get("id")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    KernelError::AuditArchive(
                        "audit archive JSONL entry id must be a string".to_owned(),
                    )
                })?;
            let occurred_text = object
                .get("occurred_at")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    KernelError::AuditArchive(
                        "audit archive JSONL entry occurred_at must be a string".to_owned(),
                    )
                })?;
            let occurred_at = UtcTimestamp::parse(occurred_text).map_err(|_| {
                KernelError::AuditArchive(
                    "audit archive JSONL entry occurred_at is not canonical RFC 3339 UTC"
                        .to_owned(),
                )
            })?;
            let parsed_id = parse_uuid(id)?;
            if first.is_none() {
                first = Some((parsed_id.to_string(), occurred_at));
            }
            last = Some((parsed_id.to_string(), occurred_at));
            line_count = line_count.saturating_add(1);
        }
        if line_count != batch.row_count || line_count != manifest.row_count {
            return Err(KernelError::AuditArchive(
                "audit archive JSONL row count does not match the registered batch".to_owned(),
            ));
        }
        let first = first.ok_or_else(|| {
            KernelError::AuditArchive("audit archive JSONL has no rows".to_owned())
        })?;
        let last = last.ok_or_else(|| {
            KernelError::AuditArchive("audit archive JSONL has no rows".to_owned())
        })?;
        if first.0 != batch.min_audit_id.to_string()
            || first.1 != batch.min_occurred_at
            || last.0 != batch.max_audit_id.to_string()
            || last.1 != batch.max_occurred_at
        {
            return Err(KernelError::AuditArchive(
                "audit archive JSONL boundaries do not match the registered batch".to_owned(),
            ));
        }
        Ok(())
    }

    fn verify_manifest_fields(
        &self,
        batch: &ArchiveBatchRow,
        manifest: &ArchiveManifestWire,
        expected_jsonl: &str,
    ) -> Result<(), KernelError> {
        if manifest.manifest_version != ARCHIVE_MANIFEST_VERSION {
            return Err(KernelError::AuditArchive(
                "audit archive manifest version is unsupported".to_owned(),
            ));
        }
        if manifest.batch_id != batch.batch_id.to_string()
            || manifest.tenant_id != batch.tenant_id.to_string()
            || manifest.row_count != batch.row_count
            || manifest.min_audit_id != batch.min_audit_id.to_string()
            || manifest.max_audit_id != batch.max_audit_id.to_string()
            || manifest.sha256_hex != batch.sha256_hex
            || manifest.archive_uri != expected_jsonl
            || manifest.archive_uri != batch.archive_uri
        {
            return Err(KernelError::AuditArchive(
                "audit archive manifest metadata does not match the registered batch".to_owned(),
            ));
        }
        let manifest_cutoff = parse_timestamp(&manifest.cutoff_occurred_at)?;
        let manifest_min = parse_timestamp(&manifest.min_occurred_at)?;
        let manifest_max = parse_timestamp(&manifest.max_occurred_at)?;
        if manifest_cutoff != batch.cutoff_occurred_at
            || manifest_min != batch.min_occurred_at
            || manifest_max != batch.max_occurred_at
        {
            return Err(KernelError::AuditArchive(
                "audit archive manifest timestamps do not match the registered batch".to_owned(),
            ));
        }
        validate_archive_sha256_hex(&manifest.sha256_hex).map_err(audit_error)?;
        validate_archive_uri(&manifest.archive_uri).map_err(audit_error)?;
        Ok(())
    }

    async fn purge_batch(
        &mut self,
        batch: &ArchiveBatchRow,
        chunk_limit: u32,
    ) -> Result<u64, KernelError> {
        validate_archive_purge_conservation(batch.purged_rows, 0, batch.row_count)
            .map_err(audit_error)?;
        let correlation_id = Uuid::now_v7();
        let mut total_deleted: u64 = 0;
        loop {
            let mut tx = self.connection.begin().await?;
            let result: Result<(i64, bool), KernelError> = sqlx::query_as(
                "SELECT deleted_rows, batch_completed \
                 FROM runtime.purge_archived_audit_chunk( \
                   $1::core.jixia_uuidv7, $2::core.jixia_uuidv7, $3::integer, $4::uuid)",
            )
            .bind(batch.batch_id)
            .bind(batch.tenant_id)
            .bind(i32::try_from(chunk_limit).map_err(|_| {
                KernelError::AuditArchive("audit archive chunk limit out of range".to_owned())
            })?)
            .bind(correlation_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(KernelError::from);
            let (deleted_raw, completed) = match result {
                Ok(values) => values,
                Err(error) => {
                    let _ = tx.rollback().await;
                    return Err(error);
                }
            };
            if let Err(error) = tx.commit().await {
                return Err(error.into());
            }
            let deleted = positive_u64(deleted_raw, "purged audit row count")?;
            total_deleted = total_deleted.checked_add(deleted).ok_or_else(|| {
                KernelError::AuditArchive("purged audit row count overflow".to_owned())
            })?;
            if completed {
                break;
            }
            if deleted == 0 {
                return Err(KernelError::AuditArchive(
                    "audit archive purge made no progress while rows remain".to_owned(),
                ));
            }
        }
        Ok(total_deleted)
    }
}

pub async fn run_audit_retention(
    database_url: &str,
    options: &AuditRetentionOptions,
) -> Result<AuditRetentionReport, KernelError> {
    let mut maintenance = AuditRetentionMaintenance::connect(database_url).await?;
    let outcome = maintenance.run(options).await;
    let close_outcome = maintenance.close().await;
    let report = outcome?;
    close_outcome?;
    Ok(report)
}

fn validate_options(options: &AuditRetentionOptions) -> Result<(), KernelError> {
    validate_archive_batch_limit(options.batch_size).map_err(audit_error)?;
    if options.export_dir.as_os_str().is_empty() {
        return Err(KernelError::AuditArchive(
            "audit maintenance export directory must not be empty".to_owned(),
        ));
    }
    Ok(())
}

fn ensure_export_directory(path: &Path) -> Result<(), KernelError> {
    if path.exists() {
        if !path.is_dir() {
            return Err(KernelError::AuditArchive(
                "audit maintenance export path is not a directory".to_owned(),
            ));
        }
        return Ok(());
    }
    fs::create_dir_all(path)
        .map_err(|error| io_failure("create audit maintenance export directory", error))
}

fn sync_directory(path: &Path) -> io::Result<()> {
    let directory = File::open(path)?;
    directory.sync_all()
}

fn decode_batch_row(row: &PgRow) -> Result<ArchiveBatchRow, KernelError> {
    let batch_id_text: String = row.try_get("batch_id_text")?;
    let tenant_id_text: String = row.try_get("tenant_id_text")?;
    let cutoff_raw: SqlTimestamp = row.try_get("cutoff_occurred_at")?;
    let row_count_raw: i64 = row.try_get("row_count")?;
    let min_occurred_raw: SqlTimestamp = row.try_get("min_occurred_at")?;
    let min_audit_id_text: String = row.try_get("min_audit_id_text")?;
    let max_occurred_raw: SqlTimestamp = row.try_get("max_occurred_at")?;
    let max_audit_id_text: String = row.try_get("max_audit_id_text")?;
    let sha256_hex: String = row.try_get("sha256_hex")?;
    let archive_uri: String = row.try_get("archive_uri")?;
    let purged_rows_raw: i64 = row.try_get("purged_rows")?;
    Ok(ArchiveBatchRow {
        batch_id: parse_uuid(&batch_id_text)?,
        tenant_id: parse_uuid(&tenant_id_text)?,
        cutoff_occurred_at: UtcTimestamp::from_jiff(cutoff_raw.to_jiff()),
        row_count: positive_u64(row_count_raw, "audit archive row count")?,
        min_occurred_at: UtcTimestamp::from_jiff(min_occurred_raw.to_jiff()),
        min_audit_id: parse_uuid(&min_audit_id_text)?,
        max_occurred_at: UtcTimestamp::from_jiff(max_occurred_raw.to_jiff()),
        max_audit_id: parse_uuid(&max_audit_id_text)?,
        sha256_hex,
        archive_uri,
        purged_rows: positive_u64(purged_rows_raw, "audit archive purged row count")?,
    })
}

fn parse_timestamp(raw: &str) -> Result<UtcTimestamp, KernelError> {
    UtcTimestamp::parse(raw)
        .map_err(|_| KernelError::AuditArchive("invalid RFC 3339 UTC timestamp".to_owned()))
}

fn parse_uuid(raw: &str) -> Result<Uuid, KernelError> {
    Uuid::parse_str(raw)
        .map_err(|_| KernelError::AuditArchive("invalid UUID in audit archive metadata".to_owned()))
}

fn positive_u64(value: i64, label: &str) -> Result<u64, KernelError> {
    u64::try_from(value)
        .map_err(|_| KernelError::AuditArchive(format!("negative {label} in database")))
}

fn digest_hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        output.push(LOWER_HEX[usize::from(byte >> 4)] as char);
        output.push(LOWER_HEX[usize::from(byte & 0x0f)] as char);
    }
    output
}

fn audit_error(error: jixia_domain_audit::AuditError) -> KernelError {
    KernelError::AuditArchive(error.to_string())
}

fn io_failure(context: &str, error: io::Error) -> KernelError {
    KernelError::AuditArchive(format!("{context}: {error}"))
}

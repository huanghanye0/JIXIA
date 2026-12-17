use jixia_contracts::TenantId;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection};
use std::error::Error;
use std::str::FromStr;

fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let url = std::env::var("MIGRATOR_DATABASE_URL")?;
    sqlx::test_block_on(async move {
        let options = PgConnectOptions::from_str(&url)?.disable_statement_logging();
        let mut connection = options.connect().await?;
        let result = run(&mut connection, &args).await;
        connection.close().await?;
        result
    })
}

async fn run(
    connection: &mut sqlx::PgConnection,
    args: &[String],
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let arguments: Vec<&str> = args.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["enable-registration", slug] => {
            let result = sqlx::query("UPDATE core.tenants SET allow_self_registration=TRUE, updated_at=now() WHERE slug=$1")
                .bind(slug)
                .execute(&mut *connection)
                .await?;
            require_one(result.rows_affected(), "tenant")?;
        }
        ["set-principal-status", tenant, email, status] => {
            let tenant_id = TenantId::parse(tenant)?;
            let status = match *status {
                "active" => "active",
                "suspended" => "suspended",
                "revoked" => "revoked",
                _ => return Err("invalid principal status".into()),
            };
            let result = sqlx::query("UPDATE core.principals SET status=$1, updated_at=now() WHERE tenant_id=$2 AND lower(email)=lower($3)")
                .bind(status)
                .bind(tenant_id.as_uuid())
                .bind(email)
                .execute(&mut *connection)
                .await?;
            require_one(result.rows_affected(), "principal")?;
        }
        ["set-tenant-status", tenant, status] => {
            let tenant_id = TenantId::parse(tenant)?;
            let status = match *status {
                "active" => "active",
                "suspended" => "suspended",
                "archived" => "archived",
                _ => return Err("invalid tenant status".into()),
            };
            let result =
                sqlx::query("UPDATE core.tenants SET status=$1, updated_at=now() WHERE id=$2")
                    .bind(status)
                    .bind(tenant_id.as_uuid())
                    .execute(&mut *connection)
                    .await?;
            require_one(result.rows_affected(), "tenant")?;
        }
        ["expire-credential", tenant, email] => {
            let tenant_id = TenantId::parse(tenant)?;
            let result = sqlx::query(
                "UPDATE core.principal_credentials c SET expires_at=now()-interval '1 second', updated_at=now() FROM core.principals p WHERE c.principal_id=p.id AND c.tenant_id=p.tenant_id AND p.tenant_id=$1 AND lower(p.email)=lower($2) AND c.credential_kind='password'",
            )
            .bind(tenant_id.as_uuid())
            .bind(email)
            .execute(&mut *connection)
            .await?;
            require_one(result.rows_affected(), "credential")?;
        }
        ["verify-idempotency-safe"] => {
            let unsafe_rows: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM runtime.idempotency_keys WHERE response_body::text LIKE '%access_token%' OR response_body::text LIKE '%jxk_%' OR response_body::text LIKE '%password%'",
            )
            .fetch_one(&mut *connection)
            .await?;
            if unsafe_rows != 0 {
                return Err("idempotency response_body contains forbidden secret material".into());
            }
        }
        _ => return Err("unsupported fixture command".into()),
    }
    Ok(())
}

fn require_one(rows: u64, entity: &str) -> Result<(), Box<dyn Error + Send + Sync>> {
    if rows == 1 {
        Ok(())
    } else {
        Err(format!("expected one {entity} row, updated {rows}").into())
    }
}

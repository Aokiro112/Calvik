use anyhow::Context;
use sqlx::{postgres::PgPoolOptions, PgPool, Postgres, Transaction};
use std::time::Duration;
use uuid::Uuid;

pub async fn create_pool(database_url: &str) -> anyhow::Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(40)
        .acquire_timeout(Duration::from_secs(10))
        .connect(database_url)
        .await
        .context("failed to connect to PostgreSQL")
}

pub async fn run_migrations(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .context("failed to run Calvik SQLx migrations")
}

/// Begins a transaction strictly isolated to `tenant_id` via PostgreSQL `FORCE ROW LEVEL SECURITY`
/// (`SET LOCAL ROLE calvik_app` + transaction-scoped `app.current_tenant_id`).
pub async fn begin_tenant_tx(
    pool: &PgPool,
    tenant_id: Uuid,
) -> sqlx::Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL ROLE calvik_app")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT set_config('app.system_bypass', 'off', true)")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Begins a cross-tenant system transaction (workers, migrations, auth lookup) with explicit bypass flag.
pub async fn begin_system_tx(pool: &PgPool) -> sqlx::Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config('app.system_bypass', 'on', true)")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

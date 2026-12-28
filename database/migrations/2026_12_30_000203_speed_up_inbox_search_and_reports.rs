use laravel::db::{self, Driver, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("messages", |table| {
            table.index(["company_id", "user_id", "created_at"]);
        })
        .await?;

    if tx.driver() != Driver::Postgres {
        return Ok(());
    }

    // Searching works without this index too, only slower, so a server that doesn't offer the extension is fine...
    let is_available = db::query!(
        tx,
        "SELECT EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'pg_trgm') OR (
            has_database_privilege(current_database(), 'CREATE')
            AND EXISTS (SELECT 1 FROM pg_available_extension_versions WHERE name = 'pg_trgm' AND trusted)
        )"
    )
    .scalar::<bool>()
    .await?;
    if is_available == Some(true) {
        db::query!(tx, "CREATE EXTENSION IF NOT EXISTS pg_trgm").statement().await?;
        db::query!(
            tx,
            "CREATE INDEX messages_body_trigrams ON messages USING gin (body gin_trgm_ops)"
        )
        .statement()
        .await?;
    }

    Ok(())
}

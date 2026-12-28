use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("auto_reply_runs", |table| {
            table.index(["company_id", "created_at"]);
        })
        .await
}

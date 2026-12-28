use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("messages", |table| {
            table.foreign_id("sequence_step_id").nullable().constrained().null_on_delete();
            table.index(["sequence_step_id", "status"]);
        })
        .await?;

    tx.schema()
        .alter("companies", |table| {
            table.timestamp("sequencing_until").nullable();
        })
        .await
}

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("messages", |table| {
            table.integer("attempts").default(1);
            table.big_integer("error_code").nullable();
            table.timestamp("retry_at").nullable();
            table.jsonb("past_failures").default("[]");

            table.index("retry_at");
        })
        .await
}

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("messages", |table| {
            table.foreign_id("message_template_id").nullable().constrained().null_on_delete();
            table.jsonb("template_params").default("[]");
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
        })
        .await
}

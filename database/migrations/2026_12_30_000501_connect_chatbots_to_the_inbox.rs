use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("messages", |table| {
            table.foreign_id("chatbot_session_id").nullable().constrained().null_on_delete();
            table.index("chatbot_session_id");
        })
        .await?;

    tx.schema()
        .alter("conversations", |table| {
            table.timestamp("bots_paused_at").nullable();
        })
        .await
}

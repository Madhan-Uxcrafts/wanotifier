use laravel::db::{Driver, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("messages", |table| {
            table.string("source").length(30).nullable();
            table.timestamp("reported_at").nullable();
            table.timestamp("sent_at").nullable();
            table.timestamp("delivered_at").nullable();
            table.timestamp("read_at").nullable();
            table.string("calling_code").length(3).nullable();
            table.boolean("billable").nullable();
            table.string("pricing_category").length(40).nullable();
            table.string("pricing_type").length(40).nullable();
            table.string("pricing_model").length(20).nullable();
            table.big_integer("replied_after_seconds").nullable();
        })
        .await?;

    // Nobody saved when older messages went out, so they count on the day they were written...
    tx.query(
        "UPDATE messages SET reported_at = created_at, source = CASE \
            WHEN direction = 'inbound' THEN NULL \
            WHEN campaign_id IS NOT NULL THEN 'broadcast' \
            WHEN trigger_request_id IS NOT NULL THEN 'triggered' \
            WHEN user_id IS NOT NULL THEN 'inbox' \
            WHEN message_template_id IS NOT NULL \
                AND id NOT IN (SELECT message_id FROM auto_reply_runs WHERE message_id IS NOT NULL) THEN 'api' \
            ELSE 'auto_reply' END \
         WHERE status <> 'queued'",
    )
    .statement()
    .await?;

    // The first message someone wrote after a template, unless another template reached them in between...
    let seconds = match tx.driver() {
        Driver::Postgres => "CAST(EXTRACT(EPOCH FROM reply.created_at - messages.created_at) AS bigint)",
        _ => "CAST(strftime('%s', reply.created_at) AS integer) - CAST(strftime('%s', messages.created_at) AS integer)",
    };
    tx.query(laravel::db::AssertSqlSafe(format!(
        "UPDATE messages SET replied_after_seconds = (\
            SELECT {seconds} FROM messages AS reply \
            WHERE reply.contact_id = messages.contact_id AND reply.direction = 'inbound' AND reply.id > messages.id \
            AND NOT EXISTS (\
                SELECT 1 FROM messages AS later WHERE later.contact_id = messages.contact_id \
                AND later.message_template_id IS NOT NULL AND later.id > messages.id AND later.id < reply.id\
            ) ORDER BY reply.id LIMIT 1) \
         WHERE message_template_id IS NOT NULL AND status IN ('sent', 'delivered', 'read')"
    )))
    .statement()
    .await?;

    tx.schema()
        .alter("messages", |table| {
            table.index(["company_id", "reported_at"]);
        })
        .await
}

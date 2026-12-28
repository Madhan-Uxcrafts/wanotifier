use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("triggers", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("title");
            table.foreign_id("message_template_id").nullable().constrained().null_on_delete();
            table.text("token");
            table.string("token_hash").length(64).unique();
            table.boolean("active").default(true);
            table.integer("delay_minutes").default(0);
            table.string("audience").default("request");
            table.foreign_id("contact_id").nullable().constrained().null_on_delete();
            table.foreign_id("contact_list_id").nullable().constrained().null_on_delete();
            table.jsonb("mapping");
            table.jsonb("variables").default("[]");
            table.text("sample").nullable();
            table.timestamps();

            table.index("company_id");
        })
        .await?;

    tx.schema()
        .create("trigger_requests", |table| {
            table.id();
            table.foreign_id("trigger_id").constrained().cascade_on_delete();
            table.string("idempotency_key").nullable();
            table.text("payload");
            table.string("status");
            table.string("error").length(500).nullable();
            table.big_integer("queued").default(0);
            table.big_integer("skipped").default(0);
            table.jsonb("results").default("[]");
            table.timestamps();

            table.unique(["trigger_id", "idempotency_key"]);
            table.index("created_at");
        })
        .await?;

    tx.schema()
        .alter("messages", |table| {
            table.foreign_id("trigger_request_id").nullable().constrained().null_on_delete();
            table.index("trigger_request_id");
        })
        .await
}

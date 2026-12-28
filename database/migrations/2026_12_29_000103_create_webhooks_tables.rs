use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("webhooks", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.text("url");
            table.jsonb("events");
            table.text("secret").nullable();
            table.boolean("active").default(true);
            table.timestamps();

            table.index("company_id");
        })
        .await?;

    tx.schema()
        .create("webhook_deliveries", |table| {
            table.id();
            table.foreign_id("webhook_id").constrained().cascade_on_delete();
            table.string("delivery_id").length(36).unique();
            table.string("event");
            table.text("payload");
            table.string("status").default("pending");
            table.integer("attempts").default(0);
            table.integer("response_status").nullable();
            table.string("error").length(500).nullable();
            table.timestamp("last_attempt_at").nullable();
            table.timestamps();

            table.index(["webhook_id", "id"]);
            table.index("created_at");
        })
        .await
}

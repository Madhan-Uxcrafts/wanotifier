use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("conversations", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.foreign_id("contact_id").unique().constrained().cascade_on_delete();
            table.foreign_id("assigned_user_id").nullable().references("users").null_on_delete();
            table.string("status").default("open");
            table.boolean("unread").default(false);
            table.timestamp("last_message_at");
            table.timestamp("last_inbound_at").nullable();
            table.timestamps();

            table.index(["company_id", "status", "last_message_at"]);
        })
        .await
}

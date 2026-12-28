use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("messages", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.foreign_id("contact_id").constrained().cascade_on_delete();
            table.foreign_id("campaign_id").nullable().constrained().cascade_on_delete();
            table.string("direction");
            table.text("body");
            table.string("status");
            table.string("wa_message_id").nullable().unique();
            table.text("error").nullable();
            table.timestamps();

            table.index(["campaign_id", "status"]);
            table.index(["contact_id", "created_at"]);
            table.index(["company_id", "status"]);
        })
        .await
}

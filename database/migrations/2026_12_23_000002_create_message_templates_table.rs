use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("message_templates", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("name").length(512);
            table.string("category");
            table.string("language").length(10);
            table.string("header_text").length(60).nullable();
            table.text("body");
            table.string("footer").length(60).nullable();
            table.jsonb("buttons").default("[]");
            table.string("status").default("draft");
            table.string("meta_template_id").nullable();
            table.text("rejection_reason").nullable();
            table.timestamps();

            table.unique(["company_id", "name"]);
        })
        .await
}

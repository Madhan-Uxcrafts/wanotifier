use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("campaigns", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("title");
            table.foreign_id("message_template_id").constrained();
            table.jsonb("body_params").default("[]");
            table.timestamp("launched_at").nullable();
            table.timestamps();

            table.index("company_id");
        })
        .await?;

    tx.schema()
        .create("campaign_contact_list", |table| {
            table.foreign_id("campaign_id").constrained().cascade_on_delete();
            table.foreign_id("contact_list_id").constrained().cascade_on_delete();

            table.unique(["campaign_id", "contact_list_id"]);
        })
        .await
}

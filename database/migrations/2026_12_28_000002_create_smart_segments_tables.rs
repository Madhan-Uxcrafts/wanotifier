use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("smart_segments", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("name").length(25);
            table.json("filters");
            table.timestamps();

            table.unique(["company_id", "name"]);
        })
        .await?;

    tx.schema()
        .create("campaign_smart_segment", |table| {
            table.foreign_id("campaign_id").constrained().cascade_on_delete();
            table.foreign_id("smart_segment_id").constrained().cascade_on_delete();

            table.unique(["campaign_id", "smart_segment_id"]);
        })
        .await
}

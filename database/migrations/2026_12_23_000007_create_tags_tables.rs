use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tags", |table| {
            table.id();
            table.string("name").unique();
            table.string("color").length(20).default("slate");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("contact_tag", |table| {
            table.foreign_id("contact_id").constrained().cascade_on_delete();
            table.foreign_id("tag_id").constrained().cascade_on_delete();

            table.unique(["contact_id", "tag_id"]);
        })
        .await
}

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("contacts", |table| {
            table.string("last_name").nullable();
            table.string("picture_path").nullable();
            table.boolean("saved").default(true);
        })
        .await?;

    tx.schema()
        .alter("contact_lists", |table| {
            table.boolean("is_default").default(false);
        })
        .await?;

    tx.schema()
        .create("contact_attributes", |table| {
            table.id();
            table.foreign_id("contact_id").constrained().cascade_on_delete();
            table.string("name").length(50);
            table.string("value").length(500);
            table.timestamps();

            table.unique(["contact_id", "name"]);
            table.index(["name", "value"]);
        })
        .await
}

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("contacts", |table| {
            table.id();
            table.string("name");
            table.string("phone").length(20).unique();
            table.string("email").nullable();
            table.boolean("subscribed").default(true);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("contact_lists", |table| {
            table.id();
            table.string("name").unique();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("contact_contact_list", |table| {
            table.foreign_id("contact_id").constrained().cascade_on_delete();
            table.foreign_id("contact_list_id").constrained().cascade_on_delete();

            table.unique(["contact_id", "contact_list_id"]);
        })
        .await
}

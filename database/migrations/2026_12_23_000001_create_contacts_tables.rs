use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("contacts", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("name");
            table.string("phone").length(20);
            table.string("email").nullable();
            table.boolean("subscribed").default(true);
            table.timestamps();

            table.unique(["company_id", "phone"]);
        })
        .await?;

    tx.schema()
        .create("contact_lists", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("name");
            table.timestamps();

            table.unique(["company_id", "name"]);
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

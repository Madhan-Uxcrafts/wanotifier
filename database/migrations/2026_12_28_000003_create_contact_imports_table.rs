use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("contact_imports", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table
                .foreign_id("contact_list_id")
                .nullable()
                .constrained()
                .null_on_delete();
            table.json("tag_ids");
            table.boolean("subscribed").default(true);
            table.string("path");
            table.json("columns");
            table.json("mapping");
            table.string("status").default("draft");
            table.integer("processed").default(0);
            table.integer("skipped").default(0);
            table.integer("total").default(0);
            table.timestamp("started_at").nullable();
            table.timestamp("finished_at").nullable();
            table.timestamps();
        })
        .await
}

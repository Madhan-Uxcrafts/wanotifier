use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("auto_replies", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("keyword");
            table.string("match_type").default("exact");
            table.text("reply");
            table.boolean("active").default(true);
            table.timestamps();

            table.index("company_id");
        })
        .await
}

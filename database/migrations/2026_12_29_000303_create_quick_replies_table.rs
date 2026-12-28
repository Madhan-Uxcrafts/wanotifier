use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("quick_replies", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("shortcut").length(30);
            table.jsonb("content");
            table.timestamps();

            table.unique(["company_id", "shortcut"]);
        })
        .await
}

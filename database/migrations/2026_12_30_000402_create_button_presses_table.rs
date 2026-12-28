use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("button_presses", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.foreign_id("message_id").constrained().cascade_on_delete();
            table.string("button");
            table.timestamps();

            table.unique(["message_id", "button"]);
            table.index(["company_id", "created_at"]);
        })
        .await
}

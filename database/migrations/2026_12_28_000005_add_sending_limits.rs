use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("companies", |table| {
            table.big_integer("daily_template_limit").default(1000);
            table.timestamp("broadcasting_until").nullable();
        })
        .await?;

    tx.schema()
        .create("template_sends", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.big_integer("messages");
            table.timestamps();

            table.index(["company_id", "created_at"]);
        })
        .await
}

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("companies", |table| {
            table.string("currency").length(3).nullable();
        })
        .await?;

    tx.schema()
        .create("message_prices", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("category").length(40);
            table.string("calling_code").length(3).default("");
            table.big_integer("millionths");
            table.timestamps();

            table.unique(["company_id", "category", "calling_code"]);
        })
        .await
}

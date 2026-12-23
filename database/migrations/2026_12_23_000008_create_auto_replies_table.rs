use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("auto_replies", |table| {
            table.id();
            table.string("keyword");
            table.string("match_type").default("exact");
            table.text("reply");
            table.boolean("active").default(true);
            table.timestamps();
        })
        .await
}

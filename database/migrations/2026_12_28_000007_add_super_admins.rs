use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.boolean("is_super_admin").default(false);
        })
        .await?;

    tx.schema()
        .create("admin_actions", |table| {
            table.id();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.string("user_name");
            table.foreign_id("company_id").nullable().constrained().null_on_delete();
            table.string("company_name");
            table.string("action");
            table.string("details").nullable();
            table.timestamps();
        })
        .await
}

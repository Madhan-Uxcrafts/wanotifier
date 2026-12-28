use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("contacts", |table| {
            table.string("phone").length(20).nullable().change();
            // A country code, a dot and up to 128 characters...
            table.string("wa_user_id").length(150).nullable();
            table.string("username").nullable();
            table.unique(["company_id", "wa_user_id"]);
        })
        .await
}

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("whatsapp_accounts", |table| {
            table.string("verify_token").default("");
        })
        .await
}

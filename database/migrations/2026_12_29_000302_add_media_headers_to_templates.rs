use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("message_templates", |table| {
            table.string("header_media_kind").nullable();
            table
                .foreign_id("header_media_id")
                .nullable()
                .references("media_files")
                .null_on_delete();
        })
        .await?;

    tx.schema()
        .alter("campaigns", |table| {
            table
                .foreign_id("header_media_id")
                .nullable()
                .references("media_files")
                .null_on_delete();
            table.jsonb("button_params").default("[]");
        })
        .await?;

    // Meta wants the app's ID when a template's sample file is uploaded...
    tx.schema()
        .alter("whatsapp_accounts", |table| {
            table.string("app_id").nullable();
        })
        .await
}

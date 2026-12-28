use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("messages", |table| {
            table.jsonb("content").nullable();
            table.jsonb("received").nullable();
            table
                .foreign_id("template_header_media_id")
                .nullable()
                .references("media_files")
                .null_on_delete();
            table.jsonb("template_button_params").default("[]");
        })
        .await
}

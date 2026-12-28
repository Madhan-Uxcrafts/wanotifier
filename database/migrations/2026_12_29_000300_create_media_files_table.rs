use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("media_files", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.string("kind");
            table.string("name");
            table.string("mime_type");
            table.big_integer("size");
            table.string("path");
            table.string("wa_media_id").nullable();
            table.string("wa_phone_number_id").nullable();
            table.timestamp("wa_uploaded_at").nullable();
            table.timestamps();

            table.index("company_id");
        })
        .await
}

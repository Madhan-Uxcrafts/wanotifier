use laravel::db::{self, Transaction};
use serde_json::json;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("auto_replies", |table| {
            table.jsonb("keywords").default("[]");
            table.jsonb("content").nullable();
            table
                .foreign_id("message_template_id")
                .nullable()
                .constrained()
                .null_on_delete();
            table.jsonb("template_values").nullable();
        })
        .await?;

    for row in db::query!(tx, "SELECT id, keyword, reply FROM auto_replies").select().await? {
        let (id, keyword, reply): (i64, String, String) =
            (row.try_get("id")?, row.try_get("keyword")?, row.try_get("reply")?);
        db::table("auto_replies")
            .filter(db::col("id").eq(id))
            .update(db::values! {
                keywords: json!([keyword]),
                content: json!({ "type": "text", "body": reply }),
            })
            .await?;
    }

    tx.schema()
        .alter("auto_replies", |table| {
            table.drop_column(["keyword", "reply"]);
        })
        .await?;

    tx.schema()
        .create("auto_reply_runs", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.foreign_id("auto_reply_id").constrained().cascade_on_delete();
            table.foreign_id("contact_id").constrained().cascade_on_delete();
            table.foreign_id("message_id").nullable().constrained().null_on_delete();
            table.text("error").nullable();
            table.timestamps();

            table.index(["auto_reply_id", "contact_id"]);
        })
        .await
}

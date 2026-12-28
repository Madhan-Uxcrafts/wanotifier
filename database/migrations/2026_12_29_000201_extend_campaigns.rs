use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("campaigns", |table| {
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.timestamp("scheduled_at").nullable();
            table.text("launch_error").nullable();
            table.timestamp("unqueued_since").nullable();
            table.jsonb("retry_waits").default("[]");
            table
                .foreign_id("sent_tag_id")
                .nullable()
                .references("tags")
                .null_on_delete();
            table
                .foreign_id("delivered_tag_id")
                .nullable()
                .references("tags")
                .null_on_delete();
            table
                .foreign_id("read_tag_id")
                .nullable()
                .references("tags")
                .null_on_delete();
            table
                .foreign_id("failed_tag_id")
                .nullable()
                .references("tags")
                .null_on_delete();
            table.boolean("unsubscribe_unreachable").default(false);
            table.integer("summary_after_hours").nullable();
            table.timestamp("finished_at").nullable();
            table.timestamp("summary_sent_at").nullable();

            table.index("scheduled_at");
            table.index("unqueued_since");
        })
        .await?;

    for name in ["campaign_included_tag", "campaign_excluded_tag"] {
        tx.schema()
            .create(name, |table| {
                table.foreign_id("campaign_id").constrained().cascade_on_delete();
                table.foreign_id("tag_id").constrained().cascade_on_delete();

                table.unique(["campaign_id", "tag_id"]);
            })
            .await?;
    }

    Ok(())
}

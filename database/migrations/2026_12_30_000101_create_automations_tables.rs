use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("automations", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("kind");
            table.timestamp("active_since").nullable();
            table.jsonb("content").nullable();
            table.jsonb("keywords").default("[]");
            table.integer("quiet_days").nullable();
            table.integer("wait_minutes").nullable();
            table.boolean("during_office_hours").default(true);
            table.jsonb("office_hours").nullable();
            table.timestamps();

            table.unique(["company_id", "kind"]);
        })
        .await?;

    tx.schema()
        .create("automation_runs", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.foreign_id("automation_id").constrained().cascade_on_delete();
            table.foreign_id("contact_id").constrained().cascade_on_delete();
            table
                .foreign_id("incoming_message_id")
                .references("messages")
                .cascade_on_delete();
            table
                .foreign_id("message_id")
                .nullable()
                .constrained()
                .null_on_delete();
            table.timestamps();

            table.unique(["automation_id", "incoming_message_id"]);
            table.index(["automation_id", "contact_id"]);
            table.index("incoming_message_id");
            table.index("message_id");
        })
        .await
}

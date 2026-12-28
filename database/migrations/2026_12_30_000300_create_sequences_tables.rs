use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sequences", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("name");
            table.boolean("active").default(false);
            table.jsonb("start_rules");
            table.jsonb("stop_rules");
            table.boolean("stop_on_reply").default(false);
            table.boolean("can_rejoin").default(false);
            table.timestamp("paused_at").nullable();
            table.big_integer("paused_seconds").default(0);
            table.timestamps();

            table.index("company_id");
        })
        .await?;

    tx.schema()
        .create("sequence_steps", |table| {
            table.id();
            table.foreign_id("sequence_id").constrained().cascade_on_delete();
            table.integer("position");
            table.integer("wait_amount");
            table.string("wait_unit");
            table.jsonb("weekdays").default("[]");
            table.string("send_from").length(5).nullable();
            table.string("send_until").length(5).nullable();
            table.foreign_id("message_template_id").nullable().constrained().null_on_delete();
            table.jsonb("template_values");
            table.timestamp("removed_at").nullable();
            table.timestamps();

            table.index(["sequence_id", "position"]);
        })
        .await?;

    tx.schema()
        .create("sequence_enrollments", |table| {
            table.id();
            table.foreign_id("sequence_id").constrained().cascade_on_delete();
            table.foreign_id("contact_id").constrained().cascade_on_delete();
            // Holds the contact only while they are in the sequence, so that they can't be in it twice at once...
            table.big_integer("active_contact_id").nullable();
            table.string("status").default("active");
            table.string("stop_reason").nullable();
            table.jsonb("passed_step_ids").default("[]");
            table
                .foreign_id("next_step_id")
                .nullable()
                .references("sequence_steps")
                .null_on_delete();
            table.timestamp("next_send_at").nullable();
            table.timestamp("waiting_since");
            table.big_integer("paused_seconds").default(0);
            table.timestamp("ended_at").nullable();
            table.timestamps();

            table.unique(["sequence_id", "active_contact_id"]);
            table.index(["sequence_id", "status", "next_send_at"]);
            table.index(["sequence_id", "contact_id"]);
            table.index(["contact_id", "status"]);
            table.index("next_step_id");
        })
        .await
}

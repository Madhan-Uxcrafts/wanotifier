use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("chatbots", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("name");
            table.boolean("active").default(false);
            table.text("draft");
            table.big_integer("draft_revision").default(1);
            table.jsonb("live_trigger").nullable();
            table.timestamp("published_at").nullable();
            table.timestamps();

            table.index(["company_id", "active"]);
        })
        .await?;

    tx.schema()
        .create("chatbot_versions", |table| {
            table.id();
            table.foreign_id("chatbot_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.integer("number");
            table.text("flow");
            table.timestamps();

            table.unique(["chatbot_id", "number"]);
        })
        .await?;

    tx.schema()
        .create("chatbot_sessions", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.foreign_id("chatbot_id").constrained().cascade_on_delete();
            table.foreign_id("chatbot_version_id").constrained().cascade_on_delete();
            table.foreign_id("contact_id").constrained().cascade_on_delete();
            // The contact's ID until the session ends, so that the database allows only one at a time...
            table.big_integer("active_contact_id").nullable().unique();
            table.string("status");
            table.string("paused_status").nullable();
            table.string("step").length(40).nullable();
            table.jsonb("input").nullable();
            table.text("last_answer").nullable();
            table.integer("tries").default(0);
            table.integer("steps_taken").default(0);
            table.boolean("prompted").default(true);
            table.string("call_id").nullable();
            table.timestamp("wake_at").nullable();
            table.timestamp("queued_at").nullable();
            table.text("error").nullable();
            table.timestamp("ended_at").nullable();
            table.timestamps();

            table.index(["chatbot_id", "status"]);
            table.index(["chatbot_id", "contact_id"]);
            table.index("contact_id");
            table.index("wake_at");
        })
        .await?;

    tx.schema()
        .create("chatbot_visits", |table| {
            table.id();
            table.foreign_id("chatbot_id").constrained().cascade_on_delete();
            table.foreign_id("chatbot_session_id").constrained().cascade_on_delete();
            table.string("step").length(40);
            table.string("kind").length(30);
            table.string("outcome").nullable();
            table.text("detail").nullable();
            table.text("error").nullable();
            table.timestamps();

            table.index(["chatbot_id", "step"]);
            table.index("chatbot_session_id");
        })
        .await
}

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("conversations", |table| {
            table
                .foreign_id("assigned_team_id")
                .nullable()
                .references("teams")
                .null_on_delete();
            table.timestamp("read_at").nullable();
            table.timestamp("waiting_since").nullable();

            table.index(["company_id", "last_message_at"]);
            table.index(["assigned_user_id", "status"]);
            table.index(["assigned_team_id", "status"]);
        })
        .await?;

    tx.schema()
        .create("conversation_assignments", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.foreign_id("conversation_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.boolean("automatic").default(false);
            for column in ["from_user_id", "to_user_id"] {
                table.foreign_id(column).nullable().references("users").null_on_delete();
            }
            for column in ["from_team_id", "to_team_id"] {
                table.foreign_id(column).nullable().references("teams").null_on_delete();
            }
            table.timestamps();

            table.index(["conversation_id", "id"]);
            table.index(["company_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("first_replies", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.foreign_id("conversation_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.big_integer("waited_seconds");
            table.timestamps();

            table.index(["company_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("unread_notices", |table| {
            table.id();
            table.foreign_id("conversation_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("message_id");
            table.timestamps();

            table.unique(["conversation_id", "user_id"]);
        })
        .await
}

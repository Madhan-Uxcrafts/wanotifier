use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("inbox_settings", |table| {
            table.id();
            table.foreign_id("company_id").unique().constrained().cascade_on_delete();
            table.string("auto_assign").length(20).default("off");
            table
                .foreign_id("auto_assign_team_id")
                .nullable()
                .references("teams")
                .null_on_delete();
            // Where the turn is. It isn't a foreign key, since the turn goes on from here after they leave...
            table.big_integer("last_assigned_user_id").nullable();
            table.boolean("sends_read_receipts").default(false);
            table.boolean("saves_new_contacts").default(false);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("inbox_setting_user", |table| {
            table.foreign_id("inbox_setting_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();

            table.unique(["inbox_setting_id", "user_id"]);
        })
        .await
}

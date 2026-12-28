use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("teams", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("name").length(60);
            table.timestamps();

            table.unique(["company_id", "name"]);
        })
        .await?;

    tx.schema()
        .create("team_user", |table| {
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();

            table.unique(["team_id", "user_id"]);
            table.index("user_id");
        })
        .await?;

    tx.schema()
        .alter("memberships", |table| {
            table.string("chat_access").length(20).default("all");
            table.integer("unread_email_minutes").nullable();
        })
        .await
}

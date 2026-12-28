use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("companies", |table| {
            table.id();
            table.string("name");
            table.string("slug").unique();
            table.string("status").default("active");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("memberships", |table| {
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("role");
            table.timestamps();

            table.unique(["company_id", "user_id"]);
            table.index("user_id");
        })
        .await?;

    tx.schema()
        .create("invitations", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("email");
            table.string("role");
            table.string("token_hash").length(64).unique();
            table.timestamp("expires_at");
            table.timestamps();

            table.unique(["company_id", "email"]);
        })
        .await?;

    tx.schema()
        .create("whatsapp_accounts", |table| {
            table.id();
            table.foreign_id("company_id").unique().constrained().cascade_on_delete();
            table.string("phone_number_id").unique();
            table.string("business_account_id");
            table.text("access_token");
            table.text("app_secret");
            table.timestamps();
        })
        .await
}

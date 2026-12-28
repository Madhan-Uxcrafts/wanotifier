use laravel::db::{self, Transaction, values};

const TABLES: [&str; 8] = [
    "contacts",
    "contact_lists",
    "message_templates",
    "campaigns",
    "messages",
    "conversations",
    "tags",
    "auto_replies",
];

// Databases made before companies existed ran older versions of the migrations that create these tables.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_column("contacts", "company_id").await? {
        return Ok(());
    }

    let company_id = create_company(tx).await?;

    for table_name in TABLES {
        tx.schema()
            .alter(table_name, |table| {
                table.foreign_id("company_id").nullable();
            })
            .await?;
        db::table(table_name).update(values! { company_id: company_id }).await?;
        tx.schema()
            .alter(table_name, |table| {
                table.foreign_id("company_id").change();
                table
                    .foreign(["company_id"])
                    .references("companies", ["id"])
                    .cascade_on_delete();
            })
            .await?;
    }

    // Names and numbers only have to be unique within a company now...
    for (table_name, column) in [
        ("contacts", "phone"),
        ("contact_lists", "name"),
        ("message_templates", "name"),
        ("tags", "name"),
    ] {
        tx.schema()
            .alter(table_name, |table| {
                table.drop_unique([column]);
                table.unique(["company_id", column]);
            })
            .await?;
    }

    for table_name in ["campaigns", "auto_replies"] {
        tx.schema()
            .alter(table_name, |table| {
                table.index("company_id");
            })
            .await?;
    }
    tx.schema()
        .alter("messages", |table| {
            table.index(["company_id", "status"]);
        })
        .await?;
    tx.schema()
        .alter("conversations", |table| {
            table.drop_index(["status", "last_message_at"]);
            table.index(["company_id", "status", "last_message_at"]);
        })
        .await
}

/// Creates the company that owns the existing data. Everyone could do everything before, so the first user becomes its
/// owner and the others its admins.
async fn create_company(tx: &mut Transaction<'_>) -> laravel::Result<i64> {
    let now = laravel::now().timestamp();
    let company_id = db::query!(
        tx,
        "INSERT INTO companies (name, slug, created_at, updated_at) VALUES ('My company', 'my-company', {now}, {now}) RETURNING id"
    )
    .insert_returning_id()
    .await?
    .expect("the insert returns the new ID");

    db::query!(
        tx,
        "INSERT INTO memberships (company_id, user_id, role, created_at, updated_at) \
         SELECT {company_id}, id, CASE WHEN id = (SELECT MIN(id) FROM users) THEN 'owner' ELSE 'admin' END, {now}, {now} FROM users"
    )
    .insert()
    .await?;

    Ok(company_id)
}

use std::path::PathBuf;

use app::models::{Company, MessageContent, Role, User};
use laravel::db::{self, Json};
use laravel::testing::prelude::*;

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

/// An application on an empty SQLite file, which is the only database that the first release supported.
fn app_on_a_new_file() -> Application {
    let folder = temporary_folder();
    std::fs::create_dir_all(&folder).expect("the temporary folder can be created");
    let path = folder.join("database.sqlite");

    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", &format!("sqlite://{}?mode=rwc", path.display())),
        ])
        .create()
}

fn temporary_folder() -> PathBuf {
    std::env::temp_dir().join(format!("wanotifier-upgrade-{}", std::process::id()))
}

#[laravel::test(app = app_on_a_new_file)]
async fn a_database_from_before_companies_can_be_upgraded(app: Application) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    for statement in include_str!("fixtures/before_companies.sql").split_inclusive(";\n") {
        connection.query(statement).statement().await?;
    }

    app.command("migrate --force").await.assert_successful();

    let company = Company::query().first_or_fail().await?;
    for table in TABLES {
        app.assert_database_has(table, json!({ "id": 1, "company_id": company.id }))
            .await;
    }
    // Rebuilding the tables must not cascade to the rows that point at them...
    for table in ["contact_contact_list", "contact_tag", "campaign_contact_list"] {
        app.assert_database_count(table, 1).await;
    }
    assert_eq!(User::find_or_fail(1).await?.role_in(&company).await?, Some(Role::Owner));
    assert_eq!(User::find_or_fail(2).await?.role_in(&company).await?, Some(Role::Admin));

    let (keywords, content) = db::table("auto_replies")
        .select(["keywords", "content"])
        .first_or_fail::<(Json<Vec<String>>, MessageContent)>()
        .await?;
    assert_eq!(keywords.len(), 1);
    assert!(matches!(content, MessageContent::Text { body } if !body.is_empty()));

    let upgraded = schema().await?;
    app.command("migrate:fresh --force").await.assert_successful();
    assert_eq!(upgraded, schema().await?);
    std::fs::remove_dir_all(temporary_folder())?;

    Ok(())
}

/// Each table's columns, indexes and foreign keys, in an order that doesn't depend on how the table was made.
async fn schema() -> laravel::Result<Vec<String>> {
    let connection = db::default_connection()?;
    let mut schema = Vec::new();
    for table in TABLES {
        for column in connection.schema().columns(table).await? {
            schema.push(format!("{table} {column:?}"));
        }
        for index in connection.schema().indexes(table).await? {
            schema.push(format!("{table} {index:?}"));
        }
        for key in connection.schema().foreign_keys(table).await? {
            schema.push(format!("{table} {key:?}"));
        }
    }
    schema.sort();

    Ok(schema)
}

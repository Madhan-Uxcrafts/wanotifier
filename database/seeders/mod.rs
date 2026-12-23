use laravel::db::seeder;
use laravel::model::create;

use crate::models::{Contact, ContactList, MessageTemplate, User};

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    create!(User::factory() {
        name: "Test User",
        email: "test@example.com",
    })
    .await?;

    let list = create!(ContactList { name: "Customers" }).await?;
    let contacts = Contact::factory().count(10).create().await?;
    list.contacts().attach(&contacts).await?;

    MessageTemplate::factory().approved().create().await?;

    Ok(())
}

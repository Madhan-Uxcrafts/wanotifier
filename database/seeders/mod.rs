use laravel::db::seeder;
use laravel::model::{create, joined};

use crate::models::{Company, Contact, ContactList, Membership, MessageTemplate, Role, User};

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let company = create!(Company {
        name: "Demo Company",
        slug: "demo"
    })
    .await?;
    let user = create!(User::factory() {
        name: "Test User",
        email: "test@example.com",
    })
    .await?;
    company
        .users()
        .attach((&user, joined!(Membership { role: Role::Owner })))
        .await?;

    let list = create!(ContactList {
        company: &company,
        name: "Customers"
    })
    .await?;
    let contacts = Contact::factory().count(10).recycle(&company).create().await?;
    list.contacts().attach(&contacts).await?;

    MessageTemplate::factory().approved().recycle(&company).create().await?;

    Ok(())
}

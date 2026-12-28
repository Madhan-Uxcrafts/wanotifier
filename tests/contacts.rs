use app::models::{Company, Contact, ContactList, Role, User};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn contacts_are_listed_and_searchable(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    create!(Contact {
        company: &company,
        name: "Asha Rao",
        phone: "919876543210"
    })
    .await?;
    create!(Contact {
        company: &company,
        name: "Ravi Kumar",
        phone: "919812345678"
    })
    .await?;

    app.get(format!("/{}/contacts?search=Asha", company.slug))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Contacts/Index")
        .has_count("contacts.data", 1)
        .equals("contacts.data.0.name", "Asha Rao");

    Ok(())
}

#[laravel::test]
async fn adding_a_contact_normalizes_the_number_and_sets_lists(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;

    app.post(format!("/{}/contacts", company.slug))
        .acting_as(&user)
        .json(json!({
            "name": "Asha Rao",
            "phone": "+91 98765-43210",
            "subscribed": true,
            "list_ids": [list.id],
        }))
        .await
        .assert_redirect_to(format!("/{}/contacts", company.slug));

    let contact = Contact::first_where(Contact::phone.eq("919876543210"))
        .await?
        .expect("the contact was created");
    assert_eq!(contact.name, "Asha Rao");
    assert_eq!(list.contacts().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn two_contacts_cannot_share_a_number(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    create!(Contact {
        company: &company,
        name: "Asha Rao",
        phone: "919876543210"
    })
    .await?;

    app.post(format!("/{}/contacts", company.slug))
        .acting_as(&user)
        .json(json!({ "name": "Someone Else", "phone": "+91 98765 43210" }))
        .await
        .assert_invalid(&["phone"]);

    app.assert_database_count("contacts", 1).await;

    Ok(())
}

#[laravel::test]
async fn contacts_can_be_imported_from_csv(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    create!(Contact {
        company: &company,
        name: "Old Name",
        phone: "919876543210"
    })
    .await?;

    let csv = "name,phone,email\nAsha Rao,+91 98765 43210,ASHA@example.com\nRavi Kumar,919812345678,\nNo Phone,,\n";

    app.post(format!("/{}/contacts/import", company.slug))
        .acting_as(&user)
        .attach("file", Attachment::from_data(csv.as_bytes().to_vec(), "contacts.csv"))
        .form([("contact_list_id", list.id.to_string().as_str())])
        .await
        .assert_redirect_to(format!("/{}/contacts", company.slug));

    app.assert_database_count("contacts", 2).await;
    app.assert_database_has("contacts", json!({ "phone": "919876543210", "name": "Asha Rao" }))
        .await;
    assert_eq!(list.contacts().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn deleting_a_list_keeps_its_contacts(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let contact = Contact::factory().recycle(&company).create().await?;
    list.contacts().attach(&contact).await?;

    app.delete(format!("/{}/contact-lists/{}", company.slug, list.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    app.assert_model_missing(&list).await;
    app.assert_model_exists(&contact).await;

    Ok(())
}

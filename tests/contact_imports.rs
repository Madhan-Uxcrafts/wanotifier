use app::models::{
    Company, Contact, ContactAttribute, ContactImport, ContactList, ImportStatus, Role, Tag, User, Webhook,
};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

const SHEET: &str = "\u{feff}First,Surname,Mobile,City,Notes\n\
    Asha,\"Rao, Dr\",+91 98765 43210,Pune,skip me\n\
    Ravi,,919812345678,,\n\
    No Phone,,,,\n";

async fn upload(
    app: &Application,
    company: &Company,
    user: &User,
    list: &ContactList,
    tag: &Tag,
) -> laravel::Result<ContactImport> {
    app.post(format!("/{}/contact-imports", company.slug))
        .acting_as(user)
        .attach("file", Attachment::from_data(SHEET.as_bytes().to_vec(), "contacts.csv"))
        .form([
            ("contact_list_id", list.id.to_string().as_str()),
            ("tag_ids[]", tag.id.to_string().as_str()),
            ("subscribed", "0"),
        ])
        .await
        .assert_redirect();

    ContactImport::query().first_or_fail().await
}

#[laravel::test]
async fn mapped_columns_are_imported_without_losing_existing_details(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    Webhook::factory().recycle(&company).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let tag = Tag::factory().recycle(&company).create().await?;
    let existing = create!(Contact {
        company: &company,
        name: "Old Name",
        phone: "919876543210",
        email: "asha@example.com",
        saved: false,
    })
    .await?;

    let import = upload(&app, &company, &user, &list, &tag).await?;
    app.get(format!("/{}/contact-imports/{}/edit", company.slug, import.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("ContactImports/Edit")
        .equals("contact_import.total", 3)
        .equals("contact_import.columns.0.name", "First")
        .equals("contact_import.columns.1.sample", "Rao, Dr");

    app.put(format!("/{}/contact-imports/{}", company.slug, import.id))
        .acting_as(&user)
        .json(json!({ "mapping": ["first_name", "last_name", "phone", "attribute:city", ""] }))
        .await
        .assert_redirect_to(format!("/{}/contact-imports", company.slug));

    let asha = Contact::find_or_fail(existing.id).await?;
    assert_eq!(asha.name, "Asha Rao, Dr");
    assert_eq!(asha.email.as_deref(), Some("asha@example.com"));
    assert!(asha.subscribed && asha.saved);

    let ravi = Contact::first_where(Contact::phone.eq("919812345678"))
        .await?
        .expect("the new contact was imported");
    assert!(!ravi.subscribed);

    assert_eq!(list.contacts().count().await?, 2);
    assert_eq!(tag.contacts().count().await?, 2);
    assert_eq!(ContactAttribute::names_for(company.id).await?, ["city"]);

    let import = ContactImport::find_or_fail(import.id).await?;
    assert_eq!(import.status, ImportStatus::Completed);
    assert_eq!((import.processed, import.skipped, import.total), (3, 1, 3));
    disk.assert_missing(&import.path).await;
    // One import could announce thousands of contacts...
    app.assert_database_count("webhook_deliveries", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_mapping_needs_the_number_and_distinct_fields(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let tag = Tag::factory().recycle(&company).create().await?;
    let import = upload(&app, &company, &user, &list, &tag).await?;

    for mapping in [
        json!(["first_name", "", "", "", ""]),
        json!(["phone", "phone", "", "", ""]),
        json!(["phone", "attribute:Bad Name", "", "", ""]),
        json!(["phone"]),
    ] {
        app.put(format!("/{}/contact-imports/{}", company.slug, import.id))
            .acting_as(&user)
            .json(json!({ "mapping": mapping }))
            .await
            .assert_invalid(&["mapping"]);
    }

    app.assert_database_count("contacts", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_full_name_column_does_not_repeat_a_known_last_name(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let contact = create!(Contact {
        company: &company,
        name: "Asha Rao",
        last_name: "Rao",
        phone: "919876543210",
    })
    .await?;

    app.post(format!("/{}/contact-imports", company.slug))
        .acting_as(&user)
        .attach(
            "file",
            Attachment::from_data(b"Name,Phone\nAsha Rao,919876543210\n".to_vec(), "contacts.csv"),
        )
        .form([("contact_list_id", list.id.to_string().as_str())])
        .await
        .assert_redirect();
    let import = ContactImport::query().first_or_fail().await?;
    app.put(format!("/{}/contact-imports/{}", company.slug, import.id))
        .acting_as(&user)
        .json(json!({ "mapping": ["first_name", "phone"] }))
        .await
        .assert_redirect_to(format!("/{}/contact-imports", company.slug));

    assert_eq!(Contact::find_or_fail(contact.id).await?.name, "Asha Rao");

    Ok(())
}

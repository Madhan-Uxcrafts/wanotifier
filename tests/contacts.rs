use app::jobs::SendMessage;
use app::models::{Company, Contact, ContactAttribute, ContactList, MessageTemplate, Role, Tag, User};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{queue, storage};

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
            "first_name": "Asha",
            "last_name": "Rao",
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
        .json(json!({ "first_name": "Someone Else", "phone": "+91 98765 43210" }))
        .await
        .assert_invalid(&["phone"]);

    app.assert_database_count("contacts", 1).await;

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

#[laravel::test]
async fn a_contact_keeps_its_picture_and_custom_attributes(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;

    app.post(format!("/{}/contacts", company.slug))
        .acting_as(&user)
        .attach("picture", Attachment::fake_image("asha.png", 64, 64))
        .form([
            ("first_name", "Asha"),
            ("last_name", "Rao"),
            ("phone", "919876543210"),
            ("subscribed", "1"),
            ("attributes[0][name]", "city"),
            ("attributes[0][value]", "Pune"),
        ])
        .await
        .assert_redirect_to(format!("/{}/contacts", company.slug));

    let contact = Contact::query().first_or_fail().await?;
    let picture = contact.picture_path.clone().expect("the picture was stored");
    disk.assert_exists(&picture).await;
    assert_eq!((contact.name.as_str(), contact.first_name()), ("Asha Rao", "Asha"));
    app.assert_database_has("contact_attributes", json!({ "name": "city", "value": "Pune" }))
        .await;

    app.put(format!("/{}/contacts/{}", company.slug, contact.id))
        .acting_as(&user)
        .json(json!({ "first_name": "Asha", "phone": "919876543210", "remove_picture": true }))
        .await
        .assert_redirect_to(format!("/{}/contacts", company.slug));

    disk.assert_missing(&picture).await;
    app.assert_database_count("contact_attributes", 0).await;

    Ok(())
}

#[laravel::test]
async fn attribute_names_only_use_small_letters_and_underscores(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;

    app.post(format!("/{}/contacts", company.slug))
        .acting_as(&user)
        .json(json!({
            "first_name": "Asha",
            "phone": "919876543210",
            "attributes": [{ "name": "Date of birth", "value": "1991" }],
        }))
        .await
        .assert_invalid(&["attributes.0.name"]);

    Ok(())
}

#[laravel::test]
async fn contacts_without_a_list_join_the_protected_default_list(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;

    for phone in ["919876543210", "919812345678"] {
        app.post(format!("/{}/contacts", company.slug))
            .acting_as(&user)
            .json(json!({ "first_name": "Asha", "phone": phone }))
            .await
            .assert_redirect_to(format!("/{}/contacts", company.slug));
    }

    let list = ContactList::query().first_or_fail().await?;
    assert!(list.is_default);
    assert_eq!(list.contacts().count().await?, 2);

    app.delete(format!("/{}/contact-lists/{}", company.slug, list.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    app.assert_model_exists(&list).await;

    Ok(())
}

#[laravel::test]
async fn contacts_are_filtered_by_status_and_sorted(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let first = Contact::factory().recycle(&company).create().await?;
    let unsaved = create!(Contact::factory() { saved: false }).recycle(&company).await?;
    Contact::factory().unsubscribed().recycle(&company).create().await?;
    Contact::factory().create().await?;

    app.get(format!("/{}/contacts?saved=false", company.slug))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("contacts.data", 1)
        .equals("contacts.data.0.id", unsaved.id);
    app.get(format!(
        "/{}/contacts?subscribed=true&sort=created&direction=asc",
        company.slug
    ))
    .acting_as(&user)
    .await
    .assert_inertia()
    .equals("total", 3)
    .has_count("contacts.data", 2)
    .equals("contacts.data.0.id", first.id);

    Ok(())
}

#[laravel::test]
async fn bulk_actions_only_touch_the_selected_contacts_of_the_company(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let old = ContactList::factory().recycle(&company).create().await?;
    let new = ContactList::factory().recycle(&company).create().await?;
    let vip = Tag::factory().recycle(&company).create().await?;
    let contacts = Contact::factory().count(3).recycle(&company).create().await?;
    let outsider = Contact::factory().create().await?;
    old.contacts().attach(&contacts).await?;
    let ids = [contacts[0].id, contacts[1].id, outsider.id];

    for (action, target) in [
        ("move_to_list", json!({ "contact_list_id": new.id })),
        ("add_tag", json!({ "tag_id": vip.id })),
        ("unsubscribe", json!({})),
    ] {
        let mut input = json!({ "action": action, "contact_ids": ids });
        input
            .as_object_mut()
            .expect("an object")
            .extend(target.as_object().cloned().unwrap_or_default());

        app.post(format!("/{}/contacts/bulk-actions", company.slug))
            .acting_as(&user)
            .json(input)
            .await
            .assert_redirect();
    }

    assert_eq!(old.contacts().count().await?, 1);
    assert_eq!(new.contacts().count().await?, 2);
    assert_eq!(vip.contacts().count().await?, 2);
    assert!(Contact::find_or_fail(outsider.id).await?.subscribed);

    app.post(format!("/{}/contacts/bulk-actions", company.slug))
        .acting_as(&user)
        .json(json!({ "action": "delete", "all": true, "filters": { "search": "", "list": null, "tags": [], "subscribed": false, "saved": null } }))
        .await
        .assert_redirect();
    app.assert_model_exists(&contacts[2]).await;
    app.assert_database_count("contacts", 2).await;

    Ok(())
}

#[laravel::test]
async fn bulk_list_actions_reject_another_companys_list(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let contact = Contact::factory().recycle(&company).create().await?;
    let theirs = ContactList::factory().create().await?;

    app.post(format!("/{}/contacts/bulk-actions", company.slug))
        .acting_as(&user)
        .json(json!({ "action": "add_to_list", "contact_ids": [contact.id], "contact_list_id": theirs.id }))
        .await
        .assert_invalid(&["contact_list_id"]);

    Ok(())
}

#[laravel::test]
async fn a_template_can_be_sent_from_the_contacts_page(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let contact = Contact::factory().recycle(&company).create().await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;
    let theirs = MessageTemplate::factory().approved().create().await?;
    let uri = format!("/{}/contacts/{}/template-messages", company.slug, contact.id);

    app.post(&uri)
        .acting_as(&user)
        .json(json!({ "message_template_id": theirs.id, "body_params": ["Asha"] }))
        .await
        .assert_invalid(&["message_template_id"]);
    app.post(&uri)
        .acting_as(&user)
        .json(json!({ "message_template_id": template.id, "body_params": ["Asha"] }))
        .await
        .assert_redirect();

    queue.assert_pushed_times::<SendMessage>(1);
    app.assert_database_has("conversations", json!({ "contact_id": contact.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn the_export_lists_attributes_and_defuses_formulas(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let contact = create!(Contact {
        company: &company,
        name: "=1+1",
        phone: "919876543210"
    })
    .await?;
    create!(ContactAttribute {
        contact: &contact,
        name: "city",
        value: "Pune, India"
    })
    .await?;
    Contact::factory().create().await?;

    let response = app
        .get(format!("/{}/contacts/export", company.slug))
        .acting_as(&user)
        .await;
    response.assert_ok().assert_download("contacts.csv");
    assert_eq!(
        response.text(),
        "first_name,last_name,whatsapp_number,email,status,lists,tags,city\n'=1+1,,919876543210,,subscribed,,,\"Pune, India\"\n"
    );

    Ok(())
}

#[laravel::test]
async fn only_searches_that_look_like_a_number_match_phones(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    for (name, phone) in [("Batch 2", "919876543210"), ("Ravi", "919812345678")] {
        create!(Contact {
            company: &company,
            name: name,
            phone: phone
        })
        .await?;
    }

    for (search, count) in [("Batch%202", 1), ("%2B91%2098123-45678", 1), ("5678", 1), ("91", 0)] {
        app.get(format!("/{}/contacts?search={search}", company.slug))
            .acting_as(&user)
            .await
            .assert_inertia()
            .has_count("contacts.data", count);
    }

    Ok(())
}

#[laravel::test]
async fn numbers_need_between_7_and_20_digits(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;

    for phone in ["1------", "+9198765432109876543210"] {
        app.post(format!("/{}/contacts", company.slug))
            .acting_as(&user)
            .json(json!({ "first_name": "Asha", "phone": phone }))
            .await
            .assert_invalid(&["phone"]);
    }

    Ok(())
}

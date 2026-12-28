use app::jobs::{QueueBroadcast, SendMessage};
use app::models::{
    Campaign, Company, Contact, ContactAttribute, ContactList, Conversation, Message, MessageStatus, MessageTemplate,
    Role, User, WhatsAppAccount,
};
use laravel::http::client;
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;

#[laravel::test]
async fn details_are_filled_in_with_a_fallback(_app: Application) -> laravel::Result<()> {
    let mut asha = create!(Contact::factory() { name: "Asha Rao", last_name: "Rao", phone: "919876543210" }).await?;
    for (name, value) in [("city", "Navi\n Mumbai"), ("plan", " "), ("name", "Someone else")] {
        create!(ContactAttribute {
            contact: &asha,
            name: name,
            value: value
        })
        .await?;
    }
    asha.load(Contact::custom_attributes).await?;

    for (text, filled) in [
        ("{name}", "Asha Rao"),
        ("{first_name} / {last_name} / {phone}", "Asha / Rao / 919876543210"),
        ("Hi {first_name|there}!", "Hi Asha!"),
        ("{city}", "Navi Mumbai"),
        ("{plan|our free plan}", "our free plan"),
        ("{birthday|}{birthday}", ""),
        ("Save {50%} {} { name } {{first_name}}", "Save {50%} {} { name } {Asha}"),
        ("{unfinished", "{unfinished"),
        ("₹500 {city}", "₹500 Navi Mumbai"),
    ] {
        assert_eq!(asha.personalize(text), filled, "{text}");
    }
    assert_eq!(asha.missing_detail("{name} {plan|x} {birthday}"), Some("birthday"));
    assert_eq!(asha.missing_detail("{name} {birthday|x}"), None);

    Ok(())
}

#[laravel::test]
async fn broadcasts_refuse_details_nobody_has(app: Application) -> laravel::Result<()> {
    let company = connected_company().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;
    let contact = Contact::factory().recycle(&company).create().await?;
    create!(ContactAttribute {
        contact: &contact,
        name: "city",
        value: "Pune"
    })
    .await?;
    // Another company's attributes are nobody's business here...
    create!(ContactAttribute {
        contact: Contact::factory(),
        name: "plan",
        value: "Gold"
    })
    .await?;

    let save = |param: &str| {
        app.post(format!("/{}/campaigns", company.slug))
            .acting_as(&user)
            .json(json!({
                "title": "Diwali",
                "message_template_id": template.id,
                "body_params": [param],
                "contact_list_ids": [list.id],
            }))
    };
    for param in ["{frist_name}", "{plan}"] {
        save(param).await.assert_invalid(&["body_params.0"]);
    }
    for param in ["{city}", "{plan|free}", "{last_name}", "plain words"] {
        save(param).await.assert_redirect();
    }

    Ok(())
}

#[laravel::test]
async fn a_broadcast_skips_contacts_it_has_nothing_to_say_to(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("graph.facebook.com/*", json!({ "messages": [{ "id": "wamid.1" }] }));
    let queue = queue::fake().except::<QueueBroadcast>();
    let company = connected_company().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let contacts = Contact::factory().count(2).recycle(&company).create().await?;
    list.contacts().attach(&contacts).await?;
    create!(ContactAttribute {
        contact: &contacts[0],
        name: "city",
        value: "Pune"
    })
    .await?;
    let campaign = create!(Campaign::factory() { body_params: vec!["{city}".to_owned()] })
        .recycle(&company)
        .await?;
    campaign.contact_lists().attach(&list).await?;

    app.post(format!("/{}/campaigns/{}/launch", company.slug, campaign.id))
        .acting_as(&user)
        .await;
    queue.assert_pushed_times::<SendMessage>(2);
    let messages = Message::query().order_by(Message::contact_id).get().await?;
    assert_eq!(messages[0].body, "Hello Pune, thanks for being with us!");

    for message in &messages {
        app.job(SendMessage {
            message: message.clone(),
        })
        .await
        .assert_succeeded();
    }
    let messages = Message::query().order_by(Message::contact_id).get().await?;
    assert_eq!(messages[0].status, MessageStatus::Sent);
    assert_eq!(messages[1].status, MessageStatus::Failed);
    assert!(
        messages[1]
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("lacks a detail")
    );

    Ok(())
}

#[laravel::test]
async fn single_templates_are_personalized_too(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = connected_company().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;
    let contact = create!(Contact::factory() { name: "Asha Rao", last_name: "Rao" })
        .recycle(&company)
        .await?;
    create!(ContactAttribute {
        contact: &contact,
        name: "city",
        value: "Pune"
    })
    .await?;
    let conversation = create!(Conversation::factory() { contact: &contact })
        .recycle(&company)
        .await?;

    for uri in [
        format!("/{}/contacts/{}/template-messages", company.slug, contact.id),
        format!("/{}/conversations/{}/replies", company.slug, conversation.id),
    ] {
        let send = |param: &str| {
            app.post(&uri)
                .acting_as(&agent)
                .json(json!({ "message_template_id": template.id, "body_params": [param] }))
        };
        send("{plan}").await.assert_invalid(&["body_params"]);
        send("{first_name} in {city}{plan|}").await.assert_redirect();
    }

    app.assert_database_count("messages", 2).await;
    app.assert_database_count("template_sends", 2).await;
    queue.assert_not_pushed_where::<SendMessage>(|job| job.message.template_params[0] != "Asha in Pune");

    Ok(())
}

async fn connected_company() -> laravel::Result<Company> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company }).await?;

    Ok(company)
}

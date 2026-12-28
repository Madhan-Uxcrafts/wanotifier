use app::actions::sequences;
use app::actions::webhooks::record;
use app::jobs::SendMessage;
use app::models::{
    ApiKey, Chatbot, ChatbotSession, ChatbotVersion, Company, Contact, ContactAttribute, Conversation, Direction,
    Message, MessageStatus, Role, Sequence, SequenceEnrollment, SequenceStep, SessionStatus, Tag, User,
    WhatsAppAccount,
};
use laravel::db;
use laravel::http::client;
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;

const USER_ID: &str = "IN.13491208655302741918";
const PHONE: &str = "919876543210";

async fn connected_company() -> laravel::Result<Company> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company, phone_number_id: "1001", business_account_id: "2002" })
        .await?;

    Ok(company)
}

async fn webhook(company: &Company, mut value: Value) -> laravel::Result<()> {
    let account = WhatsAppAccount::of(company.id).await?;
    value["metadata"] = json!({ "phone_number_id": "1001" });
    let payload = json!({ "entry": [{ "id": "2002", "changes": [{ "field": "messages", "value": value }] }] });

    record(&account, serde_json::from_value(payload)?).await
}

/// A message from Asha, who has a username. Without `phone`, Meta keeps her number private.
async fn asha_writes(company: &Company, id: &str, text: &str, phone: Option<&str>) -> laravel::Result<()> {
    let mut contact = json!({ "profile": { "name": "Asha Rao", "username": "asha.rao" }, "user_id": USER_ID });
    let mut message = json!({ "id": id, "from_user_id": USER_ID, "type": "text", "text": { "body": text } });
    if let Some(phone) = phone {
        contact["wa_id"] = json!(phone);
        message["from"] = json!(phone);
    }

    webhook(company, json!({ "contacts": [contact], "messages": [message] })).await
}

async fn contacts_of(company: &Company) -> laravel::Result<Vec<Contact>> {
    Contact::query()
        .filter(Contact::company_id.eq(company.id))
        .order_by(Contact::id)
        .get()
        .await
}

async fn sent_to(company: &Company, contact: &Contact, wa_message_id: &str) -> laravel::Result<Message> {
    create!(Message {
        company: company,
        contact: contact,
        direction: Direction::Outbound,
        body: "Hello",
        status: MessageStatus::Sent,
        wa_message_id: wa_message_id,
    })
    .await
}

#[laravel::test]
async fn someone_without_a_number_can_write_and_gets_an_answer(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = connected_company().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;

    asha_writes(&company, "wamid.1", "Are you open?", None).await?;
    asha_writes(&company, "wamid.2", "Hello?", None).await?;

    let [contact] = &contacts_of(&company).await?[..] else {
        panic!("one contact was added");
    };
    assert_eq!(contact.name, "Asha Rao");
    assert_eq!(contact.phone, None);
    assert_eq!(contact.wa_user_id.as_deref(), Some(USER_ID));
    assert_eq!(contact.username.as_deref(), Some("asha.rao"));

    let conversation = Conversation::first_where(Conversation::contact_id.eq(contact.id))
        .await?
        .expect("a chat was started");
    let chat = format!("/{}/conversations/{}", company.slug, conversation.id);
    app.get(&chat)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("contact.username", "asha.rao")
        .equals("contact.phone", json!(null));
    app.get(format!("/{}/conversations?filter=all&search=@asha", company.slug))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("conversations.data", 1);

    app.post(format!("{chat}/replies"))
        .acting_as(&user)
        .json(json!({ "type": "text", "body": "Yes, until six." }))
        .await
        .assert_redirect();
    let reply = Message::query()
        .filter(Message::contact_id.eq(contact.id) & Message::direction.eq(Direction::Outbound))
        .first_or_fail()
        .await?;

    let http = client::fake().with(
        "graph.facebook.com/*/1001/messages",
        json!({ "messages": [{ "id": "wamid.3" }] }),
    );
    app.job(SendMessage { message: reply.clone() }).await.assert_succeeded();
    http.assert_sent(|request| {
        request.data()["recipient"] == USER_ID
            && request.data().get("to").is_none()
            && request.data()["text"]["body"] == "Yes, until six."
    });
    assert_eq!(Message::find_or_fail(reply.id).await?.status, MessageStatus::Sent);

    Ok(())
}

#[laravel::test]
async fn other_messages_in_the_same_delivery_are_kept(_app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = connected_company().await?;

    webhook(
        &company,
        json!({ "messages": [
            { "id": "wamid.1", "from": "919812345678", "type": "text", "text": { "body": "Hi" } },
            { "id": "wamid.2", "from_user_id": USER_ID, "type": "text", "text": { "body": "Hi" } },
            { "id": "wamid.3", "type": "text", "text": { "body": "From nobody" } },
        ] }),
    )
    .await?;

    let names: Vec<_> = contacts_of(&company)
        .await?
        .into_iter()
        .map(|contact| contact.name)
        .collect();
    assert_eq!(names, ["919812345678", "WhatsApp user"]);

    Ok(())
}

#[laravel::test]
async fn a_known_contact_is_recognized_without_their_number(_app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = connected_company().await?;
    let contact = create!(Contact::factory() { company: &company, phone: PHONE }).await?;

    asha_writes(&company, "wamid.1", "With my number", Some(PHONE)).await?;
    asha_writes(&company, "wamid.2", "Without it", None).await?;

    let [found] = &contacts_of(&company).await?[..] else {
        panic!("no contact was added");
    };
    assert_eq!(found.id, contact.id);
    assert_eq!(found.name, contact.name);
    assert_eq!(found.phone.as_deref(), Some(PHONE));
    assert_eq!(
        Message::query()
            .filter(Message::contact_id.eq(contact.id))
            .count()
            .await?,
        2
    );

    Ok(())
}

#[laravel::test]
async fn a_number_that_becomes_known_is_added(_app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = connected_company().await?;

    asha_writes(&company, "wamid.1", "Hi", None).await?;
    asha_writes(&company, "wamid.2", "Hi again", Some(PHONE)).await?;

    let [contact] = &contacts_of(&company).await?[..] else {
        panic!("one contact was added");
    };
    assert_eq!(contact.phone.as_deref(), Some(PHONE));

    Ok(())
}

#[laravel::test]
async fn delivery_updates_teach_us_the_user_id(_app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = connected_company().await?;
    let contact = create!(Contact::factory() { company: &company, phone: PHONE }).await?;
    sent_to(&company, &contact, "wamid.out").await?;
    let stranger = create!(Contact::factory() { company: Company::factory(), phone: PHONE }).await?;

    let update = json!({ "id": "wamid.out", "status": "delivered", "recipient_user_id": USER_ID });
    webhook(&company, json!({ "statuses": [update] })).await?;
    asha_writes(&company, "wamid.in", "Thanks", None).await?;

    let contact = Contact::find_or_fail(contact.id).await?;
    assert_eq!(contact.wa_user_id.as_deref(), Some(USER_ID));
    assert_eq!(contacts_of(&company).await?.len(), 1);
    assert_eq!(Contact::find_or_fail(stranger.id).await?.wa_user_id, None);

    Ok(())
}

#[laravel::test]
async fn two_contacts_who_are_the_same_person_are_merged(_app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = connected_company().await?;
    let imported = create!(Contact::factory() { company: &company, name: "Asha from the shop", phone: PHONE }).await?;
    sent_to(&company, &imported, "wamid.out").await?;
    Conversation::record_inbound(&imported).await?;

    asha_writes(&company, "wamid.1", "Hi", None).await?;
    asha_writes(&company, "wamid.2", "STOP", None).await?;
    let [_, private] = &contacts_of(&company).await?[..] else {
        panic!("nothing shows yet that they are the same person");
    };
    assert!(!private.subscribed);
    let tag = Tag::factory().recycle(&company).create().await?;
    private.tags().attach(tag.id).await?;
    let conversation = Conversation::first_where(Conversation::contact_id.eq(private.id))
        .await?
        .expect("they have a chat");
    db::table("first_replies")
        .insert(db::values! {
            company_id: company.id,
            conversation_id: conversation.id,
            user_id: User::factory().create().await?.id,
            waited_seconds: 60,
        })
        .await?;
    create!(ContactAttribute {
        contact: private,
        name: "city",
        value: "Pune"
    })
    .await?;

    let update = json!({ "id": "wamid.out", "status": "delivered", "recipient_user_id": USER_ID });
    webhook(&company, json!({ "statuses": [update] })).await?;

    let [contact] = &contacts_of(&company).await?[..] else {
        panic!("the contacts were merged");
    };
    assert_eq!(contact.id, imported.id);
    assert_eq!(contact.name, "Asha from the shop");
    assert_eq!(contact.phone.as_deref(), Some(PHONE));
    assert_eq!(contact.wa_user_id.as_deref(), Some(USER_ID));
    assert_eq!(contact.username.as_deref(), Some("asha.rao"));
    assert!(!contact.subscribed, "who unsubscribed stays unsubscribed");
    assert!(contact.tags().exists().await?);
    assert!(contact.custom_attributes().exists().await?);
    assert_eq!(
        Message::query()
            .filter(Message::contact_id.eq(contact.id))
            .count()
            .await?,
        3
    );
    assert_eq!(db::table("first_replies").count().await?, 1);
    let conversations = Conversation::query().get().await?;
    assert_eq!(conversations.len(), 1);
    assert_eq!(conversations[0].contact_id, contact.id);

    Ok(())
}

#[laravel::test]
async fn merging_keeps_one_chatbot_and_one_place_in_a_sequence(_app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = connected_company().await?;
    let known = create!(Contact::factory() { company: &company, phone: PHONE }).await?;
    let private = create!(Contact {
        company: &company,
        name: "Asha",
        wa_user_id: USER_ID
    })
    .await?;
    let sequence = Sequence::factory().recycle(&company).create().await?;
    let other_sequence = Sequence::factory().recycle(&company).create().await?;
    for sequence in [&sequence, &other_sequence] {
        create!(SequenceStep::factory() { sequence }).recycle(&company).await?;
    }
    sequences::enroll(&sequence, &[known.id, private.id]).await?;
    sequences::enroll(&other_sequence, &[private.id]).await?;
    let chatbot = Chatbot::factory().recycle(&company).create().await?;
    let version = create!(ChatbotVersion {
        chatbot: &chatbot,
        number: 1,
        flow: chatbot.draft.clone()
    })
    .await?;
    for contact in [&known, &private] {
        create!(ChatbotSession {
            company: &company,
            chatbot: &chatbot,
            chatbot_version: &version,
            contact: contact,
            active_contact_id: contact.id,
            status: SessionStatus::Waiting,
        })
        .await?;
    }

    asha_writes(&company, "wamid.1", "Hi", Some(PHONE)).await?;

    assert_eq!(contacts_of(&company).await?.len(), 1);
    let enrollments = SequenceEnrollment::query()
        .order_by(SequenceEnrollment::id)
        .get()
        .await?;
    assert!(enrollments.iter().all(|enrollment| enrollment.contact_id == known.id));
    let places: Vec<_> = enrollments
        .iter()
        .map(|enrollment| (enrollment.sequence_id, enrollment.active_contact_id))
        .collect();
    assert_eq!(
        places,
        [
            (sequence.id, Some(known.id)),
            (sequence.id, None),
            (other_sequence.id, Some(known.id))
        ]
    );
    let sessions = ChatbotSession::query().order_by(ChatbotSession::id).get().await?;
    assert!(sessions.iter().all(|session| session.contact_id == known.id));
    assert_eq!(sessions[1].status, SessionStatus::Stopped);

    Ok(())
}

#[laravel::test]
async fn a_contact_keeps_their_chat_when_they_change_their_number(_app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = connected_company().await?;
    asha_writes(&company, "wamid.1", "Hi", Some(PHONE)).await?;

    // Meta shares the first new number and keeps the second one private...
    for (id, change) in [
        (
            "wamid.2",
            json!({ "type": "user_changed_number", "wa_id": "919812345678", "user_id": "IN.2", "previous_user_id": USER_ID }),
        ),
        (
            "wamid.3",
            json!({ "type": "user_changed_user_id", "user_id": "IN.3", "previous_user_id": "IN.2" }),
        ),
    ] {
        let message = json!({ "id": id, "type": "system", "system": change });
        webhook(&company, json!({ "messages": [message] })).await?;

        let [contact] = &contacts_of(&company).await?[..] else {
            panic!("it is still one contact");
        };
        assert_eq!(contact.wa_user_id.as_deref(), change["user_id"].as_str());
        assert_eq!(contact.phone.as_deref(), change["wa_id"].as_str());
    }
    assert_eq!(Message::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn only_contacts_known_by_user_id_can_be_saved_without_a_number(app: Application) -> laravel::Result<()> {
    let company = connected_company().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let private = create!(Contact {
        company: &company,
        name: "Asha",
        wa_user_id: USER_ID
    })
    .await?;
    let other = create!(Contact::factory() { company: &company, phone: PHONE }).await?;
    let form = json!({ "first_name": "Asha", "last_name": "Rao", "phone": "", "subscribed": true });

    app.put(format!("/{}/contacts/{}", company.slug, private.id))
        .acting_as(&user)
        .json(&form)
        .await
        .assert_redirect();
    assert_eq!(Contact::find_or_fail(private.id).await?.name, "Asha Rao");

    app.put(format!("/{}/contacts/{}", company.slug, other.id))
        .acting_as(&user)
        .json(&form)
        .await
        .assert_invalid(&["phone"]);
    app.post(format!("/{}/contacts", company.slug))
        .acting_as(&user)
        .json(&form)
        .await
        .assert_invalid(&["phone"]);

    Ok(())
}

#[laravel::test]
async fn the_api_can_answer_someone_by_their_user_id(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = connected_company().await?;
    let token = ApiKey::generate();
    create!(ApiKey {
        company: &company,
        name: "Test",
        token_hash: ApiKey::hash(&token),
        last_four: "1234",
    })
    .await?;
    asha_writes(&company, "wamid.1", "Hi", None).await?;

    for (to, status) in [(USER_ID, 202), ("IN.999", 422)] {
        app.post("/api/v1/messages")
            .header("authorization", format!("Bearer {token}"))
            .json(json!({ "to": to, "text": "Hello Asha" }))
            .await
            .assert_status(status);
    }
    let contacts = app
        .get("/api/v1/contacts")
        .header("authorization", format!("Bearer {token}"))
        .await;
    contacts.assert_ok();
    let contacts: Value = contacts.json();
    assert_eq!(contacts["data"][0]["phone"], json!(null));
    assert_eq!(contacts["data"][0]["whatsapp_user_id"], USER_ID);
    assert_eq!(contacts["data"][0]["username"], "asha.rao");
    assert_eq!(contacts_of(&company).await?.len(), 1);

    Ok(())
}

use std::sync::atomic::{AtomicUsize, Ordering};

use app::actions::automations::send_slow_replies;
use app::actions::chatbots::{self, engine, wake_due};
use app::actions::webhooks::{Notification, record};
use app::console::run_chatbots;
use app::jobs::{AdvanceChatbot, SendMessage};
use app::models::{
    AutoReply, Automation, AutomationKind, Chatbot, ChatbotSession, ChatbotVersion, ChatbotVisit, Company,
    CompanyStatus, Contact, ContactAttribute, ContactList, Conversation, ConversationStatus, Direction,
    EnrollmentStatus, Flow, Message, MessageContent, MessageSource, MessageStatus, MessageTemplate, Role, Sequence,
    SequenceEnrollment, SessionStatus, Tag, User, WhatsAppAccount,
};
use laravel::http::client::{self, HttpFake, Request};
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;

const PHONE: &str = "919876543210";

/// A company with its own number, whose contact writes to it.
struct Chat {
    company: Company,
    account: WhatsAppAccount,
    received: AtomicUsize,
    http: HttpFake,
}

impl Chat {
    async fn new() -> laravel::Result<Chat> {
        Chat::with(client::fake()).await
    }

    async fn with(http: HttpFake) -> laravel::Result<Chat> {
        let sent = AtomicUsize::new(0);
        let http = http
            .with("graph.facebook.com/*", move |_: &Request| {
                let id = format!("wamid.out.{}", sent.fetch_add(1, Ordering::Relaxed));
                json!({ "messages": [{ "id": id }] })
            })
            .prevent_stray_requests();
        let company = Company::factory().create().await?;
        let account = create!(WhatsAppAccount::factory() { company: &company }).await?;

        Ok(Chat {
            company,
            account,
            received: AtomicUsize::new(0),
            http,
        })
    }

    async fn bot(&self, name: &str, flow: Value) -> laravel::Result<Chatbot> {
        publish(&self.company, name, flow).await
    }

    async fn deliver(&self, id: &str, mut message: Value) -> laravel::Result<()> {
        message["id"] = json!(id);
        message["from"] = json!(PHONE);
        let notification: Notification = serde_json::from_value(json!({ "entry": [{
            "id": self.account.business_account_id,
            "changes": [{ "field": "messages", "value": {
                "metadata": { "phone_number_id": self.account.phone_number_id },
                "contacts": [{ "wa_id": PHONE, "profile": { "name": "Asha" } }],
                "messages": [message],
            } }],
        }] }))?;

        record(&self.account, notification).await
    }

    async fn write(&self, message: Value) -> laravel::Result<()> {
        let id = format!("wamid.in.{}", self.received.fetch_add(1, Ordering::Relaxed));

        self.deliver(&id, message).await
    }

    async fn say(&self, text: &str) -> laravel::Result<()> {
        self.write(json!({ "type": "text", "text": { "body": text } })).await
    }

    async fn tap(&self, id: &str, title: &str) -> laravel::Result<()> {
        self.write(json!({ "type": "interactive", "interactive": { "button_reply": { "id": id, "title": title } } }))
            .await
    }

    /// Everything the contact got.
    async fn sent(&self) -> laravel::Result<Vec<String>> {
        Message::query()
            .filter(Message::company_id.eq(self.company.id) & Message::direction.eq(Direction::Outbound))
            .order_by(Message::id)
            .pluck(Message::body)
            .await
    }

    async fn contact(&self) -> laravel::Result<Contact> {
        Contact::query()
            .filter(Contact::company_id.eq(self.company.id))
            .first_or_fail()
            .await
    }

    async fn conversation(&self) -> laravel::Result<Conversation> {
        Conversation::query()
            .filter(Conversation::company_id.eq(self.company.id))
            .first_or_fail()
            .await
    }

    async fn session(&self) -> laravel::Result<ChatbotSession> {
        ChatbotSession::query()
            .filter(ChatbotSession::company_id.eq(self.company.id))
            .order_by(ChatbotSession::id.desc())
            .first_or_fail()
            .await
    }

    async fn attribute(&self, name: &str) -> laravel::Result<Option<String>> {
        let attribute = ContactAttribute::first_where(
            ContactAttribute::contact_id.eq(self.contact().await?.id) & ContactAttribute::name.eq(name),
        )
        .await?;

        Ok(attribute.map(|attribute| attribute.value))
    }
}

/// Makes a flow live without the checks that publishing does, so that tests can use flows that went bad later.
async fn publish(company: &Company, name: &str, flow: Value) -> laravel::Result<Chatbot> {
    let flow = Flow::read(flow).expect("the flow is valid");
    let trigger = flow.trigger.clone();
    let chatbot = create!(Chatbot {
        company: company,
        name: name,
        active: true,
        draft: flow.clone(),
        live_trigger: trigger,
    })
    .await?;
    create!(ChatbotVersion {
        chatbot: &chatbot,
        number: 1,
        flow
    })
    .await?;

    Ok(chatbot)
}

/// A flow that starts with the first step, on any message.
fn flow(steps: Value) -> Value {
    json!({ "trigger": { "on": "any_message" }, "start": steps[0]["key"], "steps": steps })
}

fn step(key: &str, action: Value, paths: Value) -> Value {
    json!({ "key": key, "action": action, "paths": paths })
}

fn message(key: &str, body: &str, paths: Value) -> Value {
    step(
        key,
        json!({ "type": "message", "content": { "type": "text", "body": body } }),
        paths,
    )
}

fn question(key: &str, body: &str, answer: &str, attribute: &str, paths: Value) -> Value {
    step(
        key,
        json!({
            "type": "question", "content": { "type": "text", "body": body }, "answer": answer, "attribute": attribute,
            "retry_message": "Please try again.", "max_tries": 2, "timeout_minutes": 60,
        }),
        paths,
    )
}

#[laravel::test]
async fn a_bot_asks_decides_and_hands_over(_app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    let agent = User::factory().member_of(&chat.company, Role::Agent).create().await?;
    chat.bot(
        "Orders",
        flow(json!([
            message("hello", "Hi {first_name}!", json!({ "next": "ask" })),
            question(
                "ask",
                "How many do you need?",
                "number",
                "quantity",
                json!({ "answered": "large" })
            ),
            step(
                "large",
                json!({ "type": "condition", "all": true, "rules": [
                    { "on": "last_answer", "is": "greater_than", "value": "100" },
                    { "on": "attribute", "name": "quantity", "is": "is_not_empty", "value": "" },
                ] }),
                json!({ "match": "person", "otherwise": "shop" }),
            ),
            step("person", json!({ "type": "hand_over", "user_id": agent.id }), json!({})),
            message("shop", "Order {quantity} at our shop.", json!({})),
        ])),
    )
    .await?;

    chat.say("Hello").await?;
    assert_eq!(chat.sent().await?, ["Hi Asha!", "How many do you need?"]);
    assert_eq!(chat.session().await?.status, SessionStatus::Waiting);

    chat.say("a few").await?;
    assert_eq!(chat.sent().await?.last().unwrap(), "Please try again.");

    chat.say("1,500").await?;
    assert_eq!(chat.attribute("quantity").await?.as_deref(), Some("1500"));
    let session = chat.session().await?;
    assert_eq!(session.status, SessionStatus::HandedOver);
    assert!(session.active_contact_id.is_none());
    let conversation = chat.conversation().await?;
    assert_eq!(conversation.assigned_user_id, Some(agent.id));
    assert!(conversation.unread && conversation.bots_paused_at.is_some());

    let messages = Message::query()
        .filter(Message::direction.eq(Direction::Outbound))
        .get()
        .await?;
    assert!(
        messages
            .iter()
            .all(|message| message.chatbot_session_id == Some(session.id) && message.user_id.is_none())
    );
    assert!(messages.iter().all(|message| message.status == MessageStatus::Sent));
    chat.http.assert_sent_count(3);

    // Nothing answers until the team is done...
    chat.say("Anyone there?").await?;
    assert_eq!(chat.sent().await?.len(), 3);

    let mut conversation = chat.conversation().await?;
    update!(conversation {
        status: ConversationStatus::Closed
    })
    .await?;
    assert!(chat.conversation().await?.bots_paused_at.is_none());
    chat.say("Hello again").await?;
    assert_eq!(chat.sent().await?.len(), 5);

    Ok(())
}

#[laravel::test]
async fn wrong_answers_run_out(_app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    chat.bot(
        "Signup",
        flow(json!([
            question(
                "ask",
                "Your email?",
                "email",
                "mail",
                json!({ "answered": "thanks", "invalid": "sorry" })
            ),
            message("thanks", "Thanks!", json!({})),
            message("sorry", "Never mind.", json!({})),
        ])),
    )
    .await?;

    for text in ["Hi", "asha", "asha@"] {
        chat.say(text).await?;
    }

    assert_eq!(chat.sent().await?, ["Your email?", "Please try again.", "Never mind."]);
    assert_eq!(chat.attribute("mail").await?, None);
    assert_eq!(chat.session().await?.status, SessionStatus::Finished);

    Ok(())
}

#[laravel::test]
async fn only_the_current_questions_buttons_count(_app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    let buttons = |body: &str| {
        json!({
            "type": "question", "answer": "choice", "retry_message": "Tap a button.", "max_tries": 3, "timeout_minutes": 5,
            "content": { "type": "buttons", "body": body, "buttons": [
                { "id": "a", "title": "Red" }, { "id": "b", "title": "Blue" },
            ] },
        })
    };
    chat.bot(
        "Colours",
        flow(json!([
            step(
                "shirt",
                buttons("Shirt?"),
                json!({ "choice:a": "red", "answered": "hat" })
            ),
            message("red", "Red it is.", json!({ "next": "hat" })),
            step("hat", buttons("Hat?"), json!({ "answered": "done" })),
            message("done", "Done.", json!({})),
        ])),
    )
    .await?;

    chat.say("Hi").await?;
    let session = chat.session().await?;
    let shirt = format!("bot:{}:shirt:a", session.id);
    chat.tap(&shirt, "Red").await?;
    assert_eq!(chat.sent().await?, ["Shirt?", "Red it is.", "Hat?"]);

    // The first question's button is still on the screen...
    chat.tap(&shirt, "Red").await?;
    assert_eq!(chat.sent().await?[3..], ["Tap a button.", "Hat?"]);

    chat.say(" blue ").await?;
    assert_eq!(chat.sent().await?.last().unwrap(), "Done.");
    assert_eq!(chat.session().await?.last_answer.as_deref(), Some("Blue"));

    Ok(())
}

#[laravel::test]
async fn the_same_delivery_counts_once(_app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    chat.bot(
        "Name",
        flow(json!([
            question("ask", "Name?", "text", "nick", json!({ "answered": "again" })),
            question("again", "City?", "text", "city", json!({ "answered": "end" })),
            step("end", json!({ "type": "end" }), json!({})),
        ])),
    )
    .await?;

    chat.say("Hi").await?;
    for _ in 0..3 {
        chat.deliver("wamid.same", json!({ "type": "text", "text": { "body": "Ash" } }))
            .await?;
    }

    assert_eq!(chat.sent().await?, ["Name?", "City?"]);
    assert_eq!(chat.attribute("nick").await?.as_deref(), Some("Ash"));
    assert_eq!(chat.attribute("city").await?, None);

    Ok(())
}

#[laravel::test]
async fn running_a_session_again_repeats_nothing(app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    let queue = queue::fake();
    chat.bot(
        "Lost",
        flow(json!([
            step(
                "tag",
                json!({ "type": "attribute", "name": "seen", "value": "yes" }),
                json!({ "next": "hi" })
            ),
            message("hi", "Hi!", json!({})),
        ])),
    )
    .await?;
    chat.say("Hello").await?;
    queue.assert_pushed_times::<AdvanceChatbot>(1);
    assert!(chat.sent().await?.is_empty());

    // The worker stopped, and the scheduler notices after a while. It queues the job only once...
    run_chatbots().await?;
    queue.assert_pushed_times::<AdvanceChatbot>(1);
    app.travel(6.minutes());
    wake_due().await?;
    wake_due().await?;
    queue.assert_pushed_times::<AdvanceChatbot>(2);

    let session = chat.session().await?;
    engine::run(session.id).await?;
    engine::run(session.id).await?;
    assert_eq!(chat.sent().await?, ["Hi!"]);
    assert_eq!(ChatbotVisit::query().count().await?, 2);
    queue.assert_pushed_times::<SendMessage>(1);

    // The same goes for a message whose own job was lost...
    app.travel(16.minutes());
    run_chatbots().await?;
    run_chatbots().await?;
    queue.assert_pushed_times::<SendMessage>(2);

    Ok(())
}

#[laravel::test]
async fn pauses_and_unanswered_questions_go_on_later(app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    chat.bot(
        "Later",
        flow(json!([
            step(
                "rest",
                json!({ "type": "wait", "seconds": 7200 }),
                json!({ "next": "ask" })
            ),
            question(
                "ask",
                "Still there?",
                "text",
                "reply",
                json!({ "answered": "end", "timeout": "bye" })
            ),
            message("bye", "Bye!", json!({})),
            step("end", json!({ "type": "end" }), json!({})),
        ])),
    )
    .await?;

    chat.say("Hi").await?;
    app.travel(1.hours());
    run_chatbots().await?;
    assert!(chat.sent().await?.is_empty());
    // Bots don't start twice for one person...
    chat.say("Hello?").await?;
    assert_eq!(ChatbotSession::query().count().await?, 1);

    app.travel(61.minutes());
    run_chatbots().await?;
    assert_eq!(chat.sent().await?, ["Still there?"]);
    app.travel(61.minutes());
    run_chatbots().await?;
    run_chatbots().await?;
    assert_eq!(chat.sent().await?, ["Still there?", "Bye!"]);

    Ok(())
}

#[laravel::test]
async fn the_reply_window_and_opt_outs_are_respected(app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    let wait_then = |next: Value| {
        flow(json!([
            step(
                "rest",
                json!({ "type": "wait", "seconds": 90000 }),
                json!({ "next": "late" })
            ),
            next,
            step(
                "plan",
                json!({ "type": "attribute", "name": "late", "value": "yes" }),
                json!({})
            ),
        ]))
    };
    let mut bot = chat
        .bot(
            "Late",
            wait_then(message("late", "Too late", json!({ "failed": "plan" }))),
        )
        .await?;
    chat.say("Hi").await?;
    app.travel(26.hours());
    run_chatbots().await?;
    assert!(chat.sent().await?.is_empty());
    assert_eq!(chat.attribute("late").await?.as_deref(), Some("yes"));

    update!(bot { active: false }).await?;
    let template = MessageTemplate::factory()
        .approved()
        .recycle(&chat.company)
        .create()
        .await?;
    let send = json!({ "type": "template", "message_template_id": template.id,
        "values": { "body_params": ["{name}"], "button_params": [], "header_media_id": null } });
    chat.bot("Template", wait_then(step("late", send, json!({})))).await?;
    chat.say("Hi").await?;
    app.travel(26.hours());
    run_chatbots().await?;
    assert_eq!(chat.sent().await?.len(), 1);

    // Opting out ends the conversation at once...
    chat.say("Hi").await?;
    assert_eq!(chat.session().await?.status, SessionStatus::Sleeping);
    chat.say("STOP").await?;
    assert_eq!(chat.session().await?.status, SessionStatus::Stopped);
    app.travel(26.hours());
    run_chatbots().await?;
    assert_eq!(chat.sent().await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn templates_count_toward_the_sending_limit(_app: Application) -> laravel::Result<()> {
    let mut chat = Chat::new().await?;
    let company = &mut chat.company;
    update!(company {
        daily_template_limit: 0
    })
    .await?;
    let template = MessageTemplate::factory()
        .approved()
        .recycle(&chat.company)
        .create()
        .await?;
    let send = json!({ "type": "template", "message_template_id": template.id,
        "values": { "body_params": ["{name}"], "button_params": [], "header_media_id": null } });
    chat.bot("Template", flow(json!([step("send", send, json!({}))])))
        .await?;

    chat.say("Hi").await?;

    assert!(chat.sent().await?.is_empty());
    let session = chat.session().await?;
    assert_eq!(session.status, SessionStatus::Failed);
    assert!(session.error.is_some());

    Ok(())
}

#[laravel::test]
async fn a_suspended_companys_bots_stop(app: Application) -> laravel::Result<()> {
    let mut chat = Chat::new().await?;
    chat.bot(
        "Later",
        flow(json!([
            step(
                "rest",
                json!({ "type": "wait", "seconds": 7200 }),
                json!({ "next": "hi" })
            ),
            message("hi", "Hi!", json!({})),
        ])),
    )
    .await?;
    chat.say("Hi").await?;
    let company = &mut chat.company;
    update!(company {
        status: CompanyStatus::Suspended
    })
    .await?;

    app.travel(3.hours());
    run_chatbots().await?;
    assert_eq!(chat.session().await?.status, SessionStatus::Stopped);
    chat.say("Hi").await?;
    assert_eq!(ChatbotSession::query().count().await?, 1);
    assert!(chat.sent().await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn contacts_are_sorted_and_subscribed(_app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    let tag = Tag::factory().recycle(&chat.company).create().await?;
    let list = ContactList::factory().recycle(&chat.company).create().await?;
    let theirs = Tag::factory().create().await?;
    chat.bot(
        "Sort",
        flow(json!([
            step(
                "tag",
                json!({ "type": "tags", "add": [tag.id, theirs.id] }),
                json!({ "next": "list" })
            ),
            step(
                "list",
                json!({ "type": "lists", "add": [list.id] }),
                json!({ "next": "check" })
            ),
            step(
                "check",
                json!({ "type": "condition", "all": true, "rules": [
                    { "on": "tag", "tag_id": tag.id, "has": true },
                    { "on": "list", "contact_list_id": list.id, "has": true },
                    { "on": "contact", "detail": "name", "is": "equals", "value": "asha" },
                ] }),
                json!({ "match": "leave" }),
            ),
            step(
                "leave",
                json!({ "type": "subscription", "subscribed": false }),
                json!({ "next": "bye" })
            ),
            message("bye", "You won't get any more messages.", json!({})),
        ])),
    )
    .await?;

    chat.say("Hi").await?;

    let contact = chat.contact().await?;
    assert_eq!(contact.tags().get().await?.keys(), [tag.id]);
    assert!(contact.contact_lists().get().await?.keys().contains(&list.id));
    assert!(!contact.subscribed);
    assert_eq!(chat.sent().await?.len(), 1);

    Ok(())
}

fn call(url: &str) -> Value {
    json!({
        "type": "call", "method": "POST", "url": url, "timeout_seconds": 5,
        "headers": [{ "name": "Authorization", "value": "Bearer secret" }],
        "fields": [{ "name": "phone", "value": "{phone}" }],
        "saves": [{ "path": "order.status", "attribute": "order_status" }],
    })
}

#[laravel::test]
async fn other_systems_are_called_once(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with("shop.example.com/orders*", json!({ "order": { "status": "shipped" } }))
        .with("shop.example.com/broken*", 500);
    let chat = Chat::with(http).await?;
    let steps = |url: &str| {
        flow(json!([
            step("call", call(url), json!({ "success": "ok", "failure": "no" })),
            message("ok", "It's {order_status}.", json!({})),
            message("no", "Something's wrong.", json!({})),
        ]))
    };
    let mut bot = chat
        .bot("Orders", steps("https://shop.example.com/orders/{name}"))
        .await?;
    chat.say("Where's my order?").await?;
    assert_eq!(chat.sent().await?, ["It's shipped."]);
    chat.http.assert_sent(|request: &Request| {
        request.url().to_string().ends_with("/orders/Asha") && request.has_header("authorization", "Bearer secret")
    });
    update!(bot { active: false }).await?;

    for url in [
        "https://shop.example.com/broken",
        "http://127.0.0.1/admin",
        "http://10.0.0.8/",
    ] {
        let mut bot = chat.bot("Broken", steps(url)).await?;
        chat.say("Hi").await?;
        assert_eq!(chat.sent().await?.last().unwrap(), "Something's wrong.");
        update!(bot { active: false }).await?;
    }

    Ok(())
}

#[laravel::test]
async fn an_interrupted_call_is_not_repeated(app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    chat.bot(
        "Orders",
        flow(json!([
            step(
                "call",
                call("https://shop.example.com/orders"),
                json!({ "failure": "no" })
            ),
            message("no", "Something's wrong.", json!({})),
        ])),
    )
    .await?;
    let queue = queue::fake();
    chat.say("Hi").await?;
    // As if the worker stopped while it waited for the answer...
    let mut session = chat.session().await?;
    update!(session {
        status: SessionStatus::Calling,
        call_id: "call-1"
    })
    .await?;

    engine::run(session.id).await?;
    assert_eq!(chat.session().await?.status, SessionStatus::Calling);
    app.travel(10.minutes());
    engine::run(session.id).await?;

    assert_eq!(chat.sent().await?, ["Something's wrong."]);
    chat.http.assert_nothing_sent();
    drop(queue);

    Ok(())
}

#[laravel::test]
async fn bots_can_start_each_other_but_not_for_ever(_app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    let mut other = chat
        .bot("Other", json!({ "trigger": { "on": "other_bots" }, "start": "hi", "steps": [message("hi", "Other here", json!({}))] }))
        .await?;
    let start = |id: i64| step("go", json!({ "type": "start_bot", "chatbot_id": id }), json!({}));
    let first = chat.bot("First", flow(json!([start(other.id)]))).await?;

    chat.say("Hi").await?;
    assert_eq!(chat.sent().await?, ["Other here"]);

    // Changed later so that they go round in a circle...
    let mut version = other.chatbot_versions().first_or_fail().await?;
    let circle = Flow::read(json!({ "start": "go", "steps": [start(first.id)] })).unwrap();
    update!(version { flow: circle }).await?;
    chat.say("Hi").await?;
    let session = chat.session().await?;
    assert_eq!(session.status, SessionStatus::Failed);
    assert!(session.steps_taken <= engine::MAX_STEPS);

    update!(other { active: false }).await?;
    chat.say("Hi").await?;
    assert_eq!(chat.session().await?.status, SessionStatus::Failed);

    // And a bot of another company can't be started at all...
    let theirs = publish(
        &Company::factory().create().await?,
        "Theirs",
        flow(json!([message("hi", "Not yours", json!({}))])),
    )
    .await?;
    let mut version = first.chatbot_versions().first_or_fail().await?;
    update!(version {
        flow: Flow::read(flow(json!([start(theirs.id)]))).unwrap()
    })
    .await?;
    chat.say("Hi").await?;
    assert_eq!(chat.session().await?.status, SessionStatus::Failed);
    assert_eq!(chat.sent().await?, ["Other here"]);

    Ok(())
}

#[laravel::test]
async fn the_team_can_take_over_and_let_the_bot_go_on(app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    let agent = User::factory().member_of(&chat.company, Role::Agent).create().await?;
    chat.bot(
        "Name",
        flow(json!([
            question("ask", "Name?", "text", "nick", json!({ "answered": "thanks" })),
            message("thanks", "Thanks, {nick}!", json!({})),
        ])),
    )
    .await?;
    chat.say("Hi").await?;
    let conversation = chat.conversation().await?;
    let path = format!("/{}/conversations/{}", chat.company.slug, conversation.id);

    app.get(&path)
        .acting_as(&agent)
        .await
        .assert_inertia()
        .equals("answering_bot", json!("Name"));
    app.post(format!("{path}/replies"))
        .acting_as(&agent)
        .json(json!({ "body": "Hello, a person here." }))
        .await
        .assert_redirect_to(&path);
    app.get(&path)
        .acting_as(&agent)
        .await
        .assert_inertia()
        .equals("answering_bot", json!(null));
    assert_eq!(chat.session().await?.status, SessionStatus::Paused);
    chat.say("Oh, hello").await?;
    assert_eq!(chat.sent().await?.len(), 2);

    app.delete(format!("{path}/takeover"))
        .acting_as(&agent)
        .await
        .assert_redirect_to(&path);
    assert_eq!(chat.session().await?.status, SessionStatus::Waiting);
    chat.say("Ash").await?;
    assert_eq!(chat.sent().await?.last().unwrap(), "Thanks, Ash!");

    chat.say("Hi").await?;
    app.post(format!("{path}/takeover"))
        .acting_as(&agent)
        .await
        .assert_redirect_to(&path);
    let conversation = chat.conversation().await?;
    assert_eq!(conversation.assigned_user_id, Some(agent.id));
    app.put(&path)
        .acting_as(&agent)
        .json(json!({ "status": "closed", "assigned_user_id": agent.id }))
        .await;
    assert_eq!(chat.session().await?.status, SessionStatus::TakenOver);
    assert!(chat.conversation().await?.bots_paused_at.is_none());

    let stranger = User::factory()
        .member_of(&Company::factory().create().await?, Role::Owner)
        .create()
        .await?;
    app.post(format!("{path}/takeover"))
        .acting_as(&stranger)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_best_match_wins_and_silences_keywords(_app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    AutoReply::factory().recycle(&chat.company).create().await?;
    let bot = |on: Value, body: &str| json!({ "trigger": on, "start": "a", "steps": [message("a", body, json!({}))] });
    let words = |how: &str, word: &str| json!({ "on": "words", "match": how, "words": [word] });
    chat.bot(
        "New",
        bot(json!({ "on": "any_message", "new_contacts_only": true }), "Welcome"),
    )
    .await?;
    chat.bot("Contains", bot(words("contains", "order"), "contains"))
        .await?;
    chat.bot("Longer", bot(words("contains", "my order"), "longer")).await?;
    chat.bot("Starts", bot(words("starts_with", "order"), "starts")).await?;
    chat.bot("Exact", bot(words("equals", "order"), "exact")).await?;
    chat.bot("Exact too", bot(words("equals", "Order"), "exact too"))
        .await?;

    for text in [
        "anything",
        "Where's my order",
        "an order",
        "order 66",
        " ORDER ",
        "anything",
        "your hours?",
    ] {
        chat.say(text).await?;
    }

    assert_eq!(
        chat.sent().await?,
        [
            "Welcome",
            "longer",
            "contains",
            "starts",
            "exact",
            "We're open 9am to 6pm, Monday to Saturday.",
        ]
    );

    Ok(())
}

#[laravel::test]
async fn people_finish_the_version_they_started(app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    let manager = User::factory().member_of(&chat.company, Role::Admin).create().await?;
    let steps = |thanks: &str| {
        flow(json!([
            question("ask", "Name?", "text", "nick", json!({ "answered": "thanks" })),
            message("thanks", thanks, json!({ "next": "end" })),
            step("end", json!({ "type": "end" }), json!({})),
        ]))
    };
    let bot = chat.bot("Name", steps("Old")).await?;
    let path = format!("/{}/chatbots/{}", chat.company.slug, bot.id);
    chat.say("Hi").await?;

    app.put(format!("{path}/draft"))
        .acting_as(&manager)
        .json(json!({ "revision": bot.draft_revision, "flow": steps("New") }))
        .await
        .assert_ok();
    app.post(format!("{path}/publication"))
        .acting_as(&manager)
        .json(json!({}))
        .await
        .assert_status(201);

    for text in ["Ash", "Hi", "Ash"] {
        chat.say(text).await?;
    }
    assert_eq!(chat.sent().await?, ["Name?", "Old", "Name?", "New"]);

    Ok(())
}

#[laravel::test]
async fn two_companies_never_share_a_bot(_app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    publish(
        &Company::factory().create().await?,
        "Theirs",
        flow(json!([message("hi", "Not yours", json!({}))])),
    )
    .await?;

    chat.say("Hi").await?;

    assert!(chat.sent().await?.is_empty());
    assert!(chatbots::winner(chat.company.id, Some("Hi"), true).await?.is_none());

    Ok(())
}

async fn switch_on(company: &Company, kind: AutomationKind) -> laravel::Result<()> {
    let mut automation = Automation::of(company.id, kind).await?;
    update!(automation {
        active_since: laravel::now(),
        content: MessageContent::text(format!("{kind:?}")),
        wait_minutes: 10,
        during_office_hours: false,
    })
    .await
}

#[laravel::test]
async fn automations_leave_a_contact_to_the_bot_until_it_hands_over(app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    switch_on(&chat.company, AutomationKind::Greeting).await?;
    switch_on(&chat.company, AutomationKind::SlowReply).await?;
    chat.bot(
        "Welcome",
        flow(json!([
            question("a", "Your name?", "text", "name", json!({ "answered": "b" })),
            step("b", json!({ "type": "hand_over" }), json!({})),
        ])),
    )
    .await?;

    chat.say("Hi").await?;
    app.travel(15.minutes());
    send_slow_replies().await?;
    assert_eq!(chat.sent().await?, ["Your name?"]);

    chat.say("Asha").await?;
    assert_eq!(chat.session().await?.status, SessionStatus::HandedOver);
    app.travel(5.minutes());
    send_slow_replies().await?;
    assert_eq!(chat.sent().await?.len(), 1);

    app.travel(6.minutes());
    send_slow_replies().await?;
    send_slow_replies().await?;
    assert_eq!(chat.sent().await?, ["Your name?", "SlowReply"]);
    let sources: Vec<Option<MessageSource>> = Message::query()
        .filter(Message::direction.eq(Direction::Outbound))
        .order_by(Message::id)
        .pluck(Message::source)
        .await?;
    assert_eq!(sources, [Some(MessageSource::Chatbot), Some(MessageSource::Automation)]);

    Ok(())
}

#[laravel::test]
async fn nobody_waits_for_the_team_after_a_bot_has_finished(app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    switch_on(&chat.company, AutomationKind::SlowReply).await?;
    chat.bot("Hours", flow(json!([message("a", "We open at nine.", json!({}))])))
        .await?;

    chat.say("When do you open?").await?;
    app.travel(30.minutes());
    send_slow_replies().await?;
    assert_eq!(chat.sent().await?, ["We open at nine."]);

    Ok(())
}

#[laravel::test]
async fn a_message_to_a_bot_ends_sequences_and_an_opt_out_ends_both(_app: Application) -> laravel::Result<()> {
    let chat = Chat::new().await?;
    switch_on(&chat.company, AutomationKind::OptOut).await?;
    chat.bot(
        "Welcome",
        flow(json!([question("a", "Your name?", "text", "name", json!({}))])),
    )
    .await?;
    let contact = create!(Contact::factory() {
        company: &chat.company,
        phone: PHONE
    })
    .await?;
    let mut enrollments = Vec::new();
    for stop_on_reply in [true, false] {
        let sequence = create!(Sequence::factory() { stop_on_reply })
            .recycle(&chat.company)
            .await?;
        enrollments.push(
            create!(SequenceEnrollment {
                sequence: &sequence,
                contact: &contact,
                active_contact_id: contact.id,
                waiting_since: laravel::now(),
            })
            .await?,
        );
    }

    chat.say("Hi").await?;
    assert_eq!(chat.sent().await?, ["Your name?"]);
    enrollments[0].refresh().await?;
    enrollments[1].refresh().await?;
    assert_eq!(enrollments[0].status, EnrollmentStatus::Stopped);
    assert_eq!(enrollments[1].status, EnrollmentStatus::Active);

    chat.say("stop").await?;
    assert_eq!(chat.sent().await?, ["Your name?", "OptOut"]);
    assert_eq!(chat.session().await?.status, SessionStatus::Stopped);
    enrollments[1].refresh().await?;
    assert_eq!(enrollments[1].status, EnrollmentStatus::Stopped);

    Ok(())
}

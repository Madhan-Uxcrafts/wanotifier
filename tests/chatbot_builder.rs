use app::models::{
    Chatbot, ChatbotSession, ChatbotVersion, ChatbotVisit, Company, Contact, ContactAttribute, ContactList, Flow,
    MediaFile, Message, MessageTemplate, Role, SessionStatus, Tag, User,
};
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

/// A company with a manager and a chatbot whose draft is `flow`.
struct Desk {
    company: Company,
    manager: User,
}

impl Desk {
    async fn new() -> laravel::Result<Desk> {
        let company = Company::factory().create().await?;
        let manager = User::factory().member_of(&company, Role::Admin).create().await?;

        Ok(Desk { company, manager })
    }

    fn path(&self, rest: &str) -> String {
        format!("/{}/chatbots{rest}", self.company.slug)
    }

    async fn bot(&self, name: &str, flow: Value) -> laravel::Result<Chatbot> {
        bot(&self.company, name, flow).await
    }

    async fn publish(&self, app: &Application, chatbot: &Chatbot) -> TestResponse {
        app.post(self.path(&format!("/{}/publication", chatbot.id)))
            .acting_as(&self.manager)
            .json(json!({}))
            .await
    }

    /// The problems that keep a flow from being published, with their steps.
    async fn problems(&self, app: &Application, flow: Value) -> laravel::Result<Vec<(Option<String>, String)>> {
        let chatbot = self.bot("Draft", flow).await?;
        let response = self.publish(app, &chatbot).await;
        response.assert_status(422);
        assert!(Chatbot::find_or_fail(chatbot.id).await?.live_trigger.is_none());
        let body: Value = response.json();

        Ok(body["issues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|issue| {
                (
                    issue["step"].as_str().map(str::to_owned),
                    issue["message"].as_str().unwrap().to_owned(),
                )
            })
            .collect())
    }
}

async fn bot(company: &Company, name: &str, flow: Value) -> laravel::Result<Chatbot> {
    create!(Chatbot {
        company: company,
        name: name,
        draft: Flow::read(flow).expect("the flow is valid")
    })
    .await
}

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

fn question(key: &str, paths: Value) -> Value {
    step(
        key,
        json!({
            "type": "question", "content": { "type": "text", "body": "Name?" }, "answer": "text", "attribute": "nick",
            "retry_message": "Again?", "max_tries": 3, "timeout_minutes": 60,
        }),
        paths,
    )
}

fn end() -> Value {
    step("end", json!({ "type": "end" }), json!({}))
}

#[laravel::test]
async fn managers_keep_a_list_of_chatbots(app: Application) -> laravel::Result<()> {
    let desk = Desk::new().await?;

    app.post(desk.path(""))
        .acting_as(&desk.manager)
        .json(json!({ "name": "Welcome" }))
        .await;
    let chatbot = Chatbot::query().first_or_fail().await?;
    assert!(!chatbot.active);
    let own = format!("/{}", chatbot.id);

    app.put(desk.path(&own))
        .acting_as(&desk.manager)
        .json(json!({ "name": "Hello" }))
        .await
        .assert_redirect_to(desk.path(""));

    // An unpublished bot can't be switched on...
    app.post(desk.path(&format!("{own}/activation")))
        .acting_as(&desk.manager)
        .await;
    assert!(!Chatbot::find_or_fail(chatbot.id).await?.active);

    app.put(desk.path(&format!("{own}/draft")))
        .acting_as(&desk.manager)
        .json(json!({ "revision": 1, "flow": flow(json!([message("hi", " Hi  ", json!({ "next": "end" })), end()])) }))
        .await
        .assert_ok()
        .assert_json(json!({ "revision": 2, "issues": [] }));
    desk.publish(&app, &chatbot).await.assert_status(201);
    app.post(desk.path(&format!("{own}/activation")))
        .acting_as(&desk.manager)
        .await;
    app.post(desk.path(&format!("{own}/copy")))
        .acting_as(&desk.manager)
        .await
        .assert_redirect_to(desk.path(""));

    let chatbots = Chatbot::query().order_by(Chatbot::id).get().await?;
    assert_eq!(chatbots.len(), 2);
    assert_eq!(chatbots[0].name, "Hello");
    assert!(chatbots[0].active && !chatbots[1].active);
    assert!(chatbots[1].live_trigger.is_none());
    assert_eq!(*chatbots[0].draft, *chatbots[1].draft);

    app.get(desk.path("")).acting_as(&desk.manager).await.assert_ok();
    app.get(desk.path(&format!("{own}/edit")))
        .acting_as(&desk.manager)
        .await
        .assert_ok();
    app.delete(desk.path(&format!("{own}/activation")))
        .acting_as(&desk.manager)
        .await;
    assert!(!Chatbot::find_or_fail(chatbot.id).await?.active);
    app.delete(desk.path(&own)).acting_as(&desk.manager).await;
    assert!(Chatbot::find(chatbot.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn only_managers_of_the_company_reach_its_chatbots(app: Application) -> laravel::Result<()> {
    let desk = Desk::new().await?;
    let theirs = bot(
        &Company::factory().create().await?,
        "Theirs",
        flow(json!([message("hi", "Hi", json!({}))])),
    )
    .await?;
    let agent = User::factory().member_of(&desk.company, Role::Agent).create().await?;

    app.get(desk.path("")).acting_as(&agent).await.assert_forbidden();

    let own = format!("/{}", theirs.id);
    for path in [own.clone(), format!("{own}/edit"), format!("{own}/export")] {
        app.get(desk.path(&path))
            .acting_as(&desk.manager)
            .await
            .assert_not_found();
    }
    for path in ["publication", "activation", "copy", "rehearsal"] {
        app.post(desk.path(&format!("{own}/{path}")))
            .acting_as(&desk.manager)
            .json(json!({ "action": { "type": "start", "text": "Hi" } }))
            .await
            .assert_not_found();
    }
    app.put(desk.path(&format!("{own}/draft")))
        .acting_as(&desk.manager)
        .json(json!({ "revision": 1, "flow": {} }))
        .await
        .assert_not_found();
    app.delete(desk.path(&own))
        .acting_as(&desk.manager)
        .await
        .assert_not_found();
    assert_eq!(Chatbot::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn two_editors_cannot_undo_each_others_work(app: Application) -> laravel::Result<()> {
    let desk = Desk::new().await?;
    let chatbot = desk.bot("Shared", json!({})).await?;
    let save = |revision: i64, body: Value| {
        app.put(desk.path(&format!("/{}/draft", chatbot.id)))
            .acting_as(&desk.manager)
            .json(json!({ "revision": revision, "flow": body }))
    };

    save(1, flow(json!([message("hi", "First", json!({}))])))
        .await
        .assert_ok();
    save(1, flow(json!([message("hi", "Second", json!({}))])))
        .await
        .assert_status(409);
    for wrong in [
        json!({ "steps": [{ "key": "Not A Key", "action": { "type": "end" } }] }),
        json!({ "steps": [end(), end()] }),
        json!({ "steps": [step("a", json!({ "type": "teleport" }), json!({}))] }),
        json!({ "surprise": true }),
    ] {
        save(2, wrong).await.assert_status(422);
    }

    let chatbot = Chatbot::find_or_fail(chatbot.id).await?;
    assert_eq!(chatbot.draft_revision, 2);
    assert_eq!(chatbot.draft.steps[0].action.texts(), ["First"]);

    Ok(())
}

#[laravel::test]
async fn incomplete_chatbots_are_not_published(app: Application) -> laravel::Result<()> {
    let desk = Desk::new().await?;
    let theirs = Company::factory().create().await?;
    let tag = Tag::factory().recycle(&theirs).create().await?;
    let list = ContactList::factory().recycle(&theirs).create().await?;
    let template = MessageTemplate::factory().approved().recycle(&theirs).create().await?;
    let stranger = User::factory().member_of(&theirs, Role::Agent).create().await?;
    let other = bot(&theirs, "Theirs", json!({})).await?;

    let problems = desk
        .problems(&app, json!({ "trigger": { "on": "words", "words": [" "] } }))
        .await?;
    assert_eq!(problems.len(), 2);
    assert!(problems.iter().all(|(step, _)| step.is_none()));

    // Nothing of another company can be used...
    let foreign = [
        json!({ "type": "tags", "add": [tag.id] }),
        json!({ "type": "lists", "remove": [list.id] }),
        json!({ "type": "template", "message_template_id": template.id }),
        json!({ "type": "hand_over", "user_id": stranger.id }),
        json!({ "type": "start_bot", "chatbot_id": other.id }),
        json!({ "type": "condition", "all": true, "rules": [{ "on": "tag", "tag_id": tag.id, "has": true }] }),
        json!({ "type": "message", "content": { "type": "image", "media_id": 987 } }),
    ];
    for action in foreign {
        let paths = json!({ "next": "end", "match": "end", "otherwise": "end" });
        let problems = desk
            .problems(&app, flow(json!([step("a", action, paths), end()])))
            .await?;
        assert!(
            problems.iter().any(|(step, _)| step.as_deref() == Some("a")),
            "{problems:?}"
        );
    }

    for (what, action) in [
        (
            "private address",
            json!({ "type": "call", "method": "GET", "url": "http://localhost/x", "timeout_seconds": 5 }),
        ),
        (
            "host from a contact",
            json!({ "type": "call", "method": "GET", "url": "https://{city|x}.example.com/", "timeout_seconds": 5 }),
        ),
        (
            "built-in detail",
            json!({ "type": "attribute", "name": "phone", "value": "1" }),
        ),
        (
            "unknown detail",
            json!({ "type": "attribute", "name": "city", "value": "{nmae}" }),
        ),
        ("no rules", json!({ "type": "condition", "all": true, "rules": [] })),
        (
            "no text",
            json!({ "type": "message", "content": { "type": "text", "body": " " } }),
        ),
    ] {
        let paths = json!({ "next": "end", "success": "end", "failure": "end", "match": "end", "otherwise": "end" });
        let problems = desk
            .problems(&app, flow(json!([step("a", action, paths), end()])))
            .await?;
        assert_eq!(problems.len(), 1, "{what}: {problems:?}");
        assert_eq!(problems[0].0.as_deref(), Some("a"), "{what}");
    }

    Ok(())
}

#[laravel::test]
async fn dead_ends_and_endless_loops_are_not_published(app: Application) -> laravel::Result<()> {
    let desk = Desk::new().await?;
    let steps_with_problems = async |steps: Value| -> laravel::Result<Vec<String>> {
        let problems = desk.problems(&app, flow(steps)).await?;
        Ok(problems.into_iter().filter_map(|(step, _)| step).collect())
    };

    let unreachable = steps_with_problems(json!([
        message("a", "Hi", json!({})),
        message("b", "Hi", json!({ "next": "end" })),
        end()
    ]))
    .await?;
    assert_eq!(unreachable, ["a", "b", "end"]);

    // A question that nobody answers doesn't stop a circle, and neither does a pause...
    let circle = steps_with_problems(json!([
        question("a", json!({ "answered": "end", "timeout": "b" })),
        step("b", json!({ "type": "wait", "seconds": 60 }), json!({ "next": "a" })),
        end(),
    ]))
    .await?;
    assert_eq!(circle, ["a", "b"]);

    let late = steps_with_problems(json!([
        step("a", json!({ "type": "wait", "seconds": 90000 }), json!({ "next": "b" })),
        message("b", "Hi", json!({ "next": "end" })),
        end(),
    ]))
    .await?;
    assert_eq!(late, ["b"]);

    let fine = desk
        .bot(
            "Fine",
            flow(json!([
                question("a", json!({ "answered": "b" })),
                message("b", "Hi {nick}", json!({ "next": "a" }))
            ])),
        )
        .await?;
    desk.publish(&app, &fine).await.assert_status(201);

    Ok(())
}

#[laravel::test]
async fn an_exported_bot_finds_its_way_in_another_company(app: Application) -> laravel::Result<()> {
    let from = Desk::new().await?;
    let to = Desk::new().await?;
    let tag = create!(Tag::factory() { company: &from.company, name: "VIP" }).await?;
    let same_tag = create!(Tag::factory() { company: &to.company, name: "VIP" }).await?;
    let list = create!(ContactList::factory() { company: &from.company, name: "Only theirs" }).await?;
    let template = MessageTemplate::factory()
        .approved()
        .recycle(&from.company)
        .create()
        .await?;
    let file = create!(MediaFile::factory() { company: &from.company }).await?;
    let chatbot = from
        .bot(
            "Orders",
            flow(json!([
                step(
                    "tag",
                    json!({ "type": "tags", "add": [tag.id] }),
                    json!({ "next": "list" })
                ),
                step(
                    "list",
                    json!({ "type": "lists", "add": [list.id] }),
                    json!({ "next": "send" })
                ),
                step(
                    "send",
                    json!({ "type": "template", "message_template_id": template.id }),
                    json!({ "next": "file" })
                ),
                step(
                    "file",
                    json!({ "type": "message", "content": { "type": "image", "media_id": file.id } }),
                    json!({ "next": "call" })
                ),
                step(
                    "call",
                    json!({
                        "type": "call", "method": "GET", "url": "https://shop.example.com", "timeout_seconds": 5,
                        "headers": [{ "name": "Authorization", "value": "Bearer secret" }],
                    }),
                    json!({ "success": "who" })
                ),
                step(
                    "who",
                    json!({ "type": "hand_over", "user_id": from.manager.id }),
                    json!({})
                ),
            ])),
        )
        .await?;

    let exported = app
        .get(from.path(&format!("/{}/export", chatbot.id)))
        .acting_as(&from.manager)
        .await;
    exported.assert_ok();
    let exported = exported.text();
    assert!(!exported.contains("secret"));

    let import = |desk: &Desk, content: String| {
        app.post(desk.path("/import"))
            .acting_as(&desk.manager)
            .attach("file", Attachment::from_data(content.into_bytes(), "bot.json"))
    };
    import(&to, exported.clone()).await;
    let imported = Chatbot::first_where(Chatbot::company_id.eq(to.company.id))
        .await?
        .expect("the bot was imported");
    assert!(!imported.active && imported.live_trigger.is_none());
    let actions = serde_json::to_value(&*imported.draft)?;
    assert_eq!(actions["steps"][0]["action"]["add"], json!([same_tag.id]));
    assert_eq!(actions["steps"][1]["action"]["add"], json!([]));
    assert_eq!(actions["steps"][2]["action"]["message_template_id"], Value::Null);
    assert_eq!(actions["steps"][3]["action"]["content"]["media_id"], json!(0));
    assert_eq!(actions["steps"][5]["action"]["user_id"], Value::Null);

    // At home, everything is still there...
    import(&from, exported.clone()).await;
    let home = Chatbot::query()
        .filter(Chatbot::company_id.eq(from.company.id))
        .order_by(Chatbot::id.desc())
        .first_or_fail()
        .await?;
    assert_eq!(home.draft.references(), chatbot.draft.references());

    let mut without_names: Value = serde_json::from_str(&exported)?;
    without_names["names"] = json!({});
    import(&from, without_names.to_string()).await;
    let nameless = Chatbot::query().order_by(Chatbot::id.desc()).first_or_fail().await?;
    assert!(nameless.draft.references().is_empty());

    for wrong in [
        "",
        "{}",
        "[1]",
        r#"{"kind":"whatsapp-chatbot","format":9,"name":"x","flow":{}}"#,
    ] {
        import(&to, wrong.to_owned()).await.assert_invalid(&["file"]);
    }
    let mut unknown: Value = serde_json::from_str(&exported)?;
    unknown["flow"]["steps"][0]["action"]["type"] = json!("teleport");
    import(&to, unknown.to_string()).await.assert_invalid(&["file"]);
    assert_eq!(Chatbot::query().count().await?, 4);

    Ok(())
}

#[laravel::test]
async fn the_test_chat_changes_nothing(app: Application) -> laravel::Result<()> {
    let desk = Desk::new().await?;
    let tag = Tag::factory().recycle(&desk.company).create().await?;
    let chatbot = desk
        .bot(
            "Try me",
            flow(json!([
                message("hi", "Hi {first_name|you}!", json!({ "next": "ask" })),
                question("ask", json!({ "answered": "tag" })),
                step(
                    "tag",
                    json!({ "type": "tags", "add": [tag.id] }),
                    json!({ "next": "call" })
                ),
                step(
                    "call",
                    json!({
                        "type": "call", "method": "POST", "url": "https://shop.example.com", "timeout_seconds": 5,
                        "saves": [{ "path": "city", "attribute": "city" }],
                    }),
                    json!({ "success": "bye", "failure": "end" })
                ),
                message("bye", "Bye {nick} in {city}", json!({ "next": "end" })),
                end(),
            ])),
        )
        .await?;
    let http = laravel::http::client::fake().prevent_stray_requests();
    let turn = async |rehearsal: &Value, action: Value| -> Value {
        let response = app
            .post(desk.path(&format!("/{}/rehearsal", chatbot.id)))
            .acting_as(&desk.manager)
            .json(json!({ "rehearsal": rehearsal, "action": action }))
            .await;
        response.assert_ok();
        response.json()
    };

    let person = json!({ "person": { "first_name": "Asha", "name": "Asha Rao", "subscribed": true } });
    let chat = turn(&person, json!({ "type": "start", "text": "Hello" })).await;
    assert_eq!(chat["events"][0]["content"]["body"], "Hi Asha!");
    assert_eq!(chat["rehearsal"]["state"], "waiting");

    let chat = turn(
        &chat["rehearsal"],
        json!({ "type": "answer", "text": " ", "choice": null }),
    )
    .await;
    assert_eq!(chat["events"][0]["content"]["body"], "Again?");
    let chat = turn(
        &chat["rehearsal"],
        json!({ "type": "answer", "text": "Ash", "choice": null }),
    )
    .await;
    assert_eq!(chat["rehearsal"]["state"], "calling");
    assert_eq!(chat["rehearsal"]["person"]["tags"], json!([tag.id]));

    let answered = json!({ "type": "call_answered", "worked": true, "values": { "city": "Pune", "other": "x" } });
    let chat = turn(&chat["rehearsal"], answered).await;
    assert_eq!(chat["rehearsal"]["state"], "ended");
    assert_eq!(
        chat["rehearsal"]["person"]["attributes"],
        json!({ "city": "Pune", "nick": "Ash" })
    );

    http.assert_nothing_sent();
    assert_eq!(Message::query().count().await?, 0);
    assert_eq!(Contact::query().count().await?, 0);
    assert_eq!(ContactAttribute::query().count().await?, 0);
    assert_eq!(ChatbotSession::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn results_show_where_people_stop(app: Application) -> laravel::Result<()> {
    let desk = Desk::new().await?;
    let steps = flow(json!([question("ask", json!({ "answered": "end" })), end()]));
    let chatbot = desk.bot("Ask", steps.clone()).await?;
    let version = create!(ChatbotVersion {
        chatbot: &chatbot,
        number: 1,
        flow: Flow::read(steps).unwrap()
    })
    .await?;
    let mut ids = Vec::new();
    for (status, outcome, error) in [
        (SessionStatus::Finished, Some("answered"), None),
        (SessionStatus::TimedOut, Some("timeout"), None),
        (SessionStatus::Waiting, None, None),
        (SessionStatus::Failed, None, Some("It broke.")),
    ] {
        let contact = Contact::factory().recycle(&desk.company).create().await?;
        let session = create!(ChatbotSession {
            company: &desk.company,
            chatbot: &chatbot,
            chatbot_version: &version,
            contact: &contact,
            status: status,
            step: "ask",
        })
        .await?;
        create!(ChatbotVisit {
            chatbot: &chatbot,
            chatbot_session: &session,
            step: "ask",
            kind: "question",
            outcome: outcome.map(str::to_owned),
            error: error.map(str::to_owned),
        })
        .await?;
        ids.push(session.id);
    }

    let steps = app::actions::chatbots::results::by_step(&chatbot).await?;
    assert_eq!(steps.len(), 1);
    assert_eq!(
        (steps[0].visits, steps[0].present, steps[0].abandoned, steps[0].errors),
        (4, 1, 2, 1)
    );
    let problems = app::actions::chatbots::results::problems(&chatbot).await?;
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].session_id, ids[3]);
    let totals = app::actions::chatbots::results::totals(desk.company.id).await?[&chatbot.id];
    assert_eq!((totals.in_progress, totals.finished, totals.contacts), (1, 3, 4));

    let own = format!("/{}", chatbot.id);
    app.get(desk.path(&format!("{own}?status=timed_out")))
        .acting_as(&desk.manager)
        .await
        .assert_ok();
    app.get(desk.path(&format!("{own}/sessions/{}", ids[0])))
        .acting_as(&desk.manager)
        .await
        .assert_ok();

    // A conversation can't be opened through another bot...
    let other = desk.bot("Other", json!({})).await?;
    app.get(desk.path(&format!("/{}/sessions/{}", other.id, ids[0])))
        .acting_as(&desk.manager)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn managers_can_ask_which_bot_answers(app: Application) -> laravel::Result<()> {
    let desk = Desk::new().await?;
    let mut chatbot = desk
        .bot(
            "Hours",
            json!({ "trigger": { "on": "words", "match": "contains", "words": ["hours"] }, "start": "end", "steps": [end()] }),
        )
        .await?;
    desk.publish(&app, &chatbot).await.assert_status(201);
    let ask = || {
        app.post(desk.path("/match"))
            .acting_as(&desk.manager)
            .json(json!({ "text": "Your hours?" }))
    };

    ask().await.assert_json(json!({ "chatbot_id": null }));
    update!(chatbot { active: true }).await?;
    ask().await.assert_json(json!({ "chatbot_id": chatbot.id }));

    Ok(())
}

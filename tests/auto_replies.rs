use app::models::{AutoReply, AutoReplyRun, Company, Contact, MatchType, MessageTemplate, Role, User};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn auto_replies_can_be_created_and_paused(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;

    app.post(format!("/{}/auto-replies", company.slug))
        .acting_as(&user)
        .json(json!({
            "keywords": ["price", " Cost ", "PRICE"],
            "match_type": "contains",
            "content": { "type": "text", "body": "Our price list: https://example.com/prices" },
            "active": true,
        }))
        .await
        .assert_redirect_to(format!("/{}/auto-replies", company.slug));

    let auto_reply = AutoReply::query().first_or_fail().await?;
    assert_eq!(*auto_reply.keywords, ["price", "Cost"]);
    assert!(auto_reply.matches("What does it COST?"));
    assert_eq!(auto_reply.match_type, MatchType::Contains);
    assert!(auto_reply.active);

    app.put(format!("/{}/auto-replies/{}", company.slug, auto_reply.id))
        .acting_as(&user)
        .json(json!({
            "keywords": ["price", " Cost ", "PRICE"],
            "match_type": "exact",
            "content": { "type": "text", "body": "Our price list: https://example.com/prices" },
            "active": false,
        }))
        .await
        .assert_redirect_to(format!("/{}/auto-replies", company.slug));

    let auto_reply = AutoReply::find_or_fail(auto_reply.id).await?;
    assert_eq!(auto_reply.match_type, MatchType::Exact);
    assert!(!auto_reply.active);

    Ok(())
}

#[laravel::test]
async fn auto_replies_need_a_keyword_and_a_reply(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;

    app.post(format!("/{}/auto-replies", company.slug))
        .acting_as(&user)
        .json(json!({ "keywords": [], "match_type": "exact", "content": { "type": "text", "body": "" } }))
        .await
        .assert_invalid(&["keywords"]);
    app.post(format!("/{}/auto-replies", company.slug))
        .acting_as(&user)
        .json(json!({ "keywords": ["price"], "match_type": "exact", "content": { "type": "text", "body": " " } }))
        .await
        .assert_invalid(&["content.body"]);

    Ok(())
}

#[laravel::test]
async fn an_approved_template_can_be_the_answer(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let draft = MessageTemplate::factory().recycle(&company).create().await?;
    let approved = MessageTemplate::factory().approved().recycle(&company).create().await?;
    let theirs = MessageTemplate::factory().approved().create().await?;
    let save = |id: i64, params: serde_json::Value| {
        app.post(format!("/{}/auto-replies", company.slug))
            .acting_as(&user)
            .json(json!({
                "keywords": ["hello"], "match_type": "exact", "message_template_id": id, "body_params": params, "active": true,
            }))
    };

    save(draft.id, json!(["{name}"]))
        .await
        .assert_invalid(&["message_template_id"]);
    save(theirs.id, json!(["{name}"]))
        .await
        .assert_invalid(&["message_template_id"]);
    save(approved.id, json!([])).await.assert_invalid(&["body_params"]);
    save(approved.id, json!(["{nmae}"]))
        .await
        .assert_invalid(&["body_params.0"]);
    save(approved.id, json!(["{name}"])).await.assert_valid(&[]);

    let auto_reply = AutoReply::query().first_or_fail().await?;
    assert_eq!(auto_reply.message_template_id, Some(approved.id));
    assert!(auto_reply.content.is_none());

    Ok(())
}

#[laravel::test]
async fn the_log_counts_runs_and_unique_contacts(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let auto_reply = AutoReply::factory().recycle(&company).create().await?;
    let contacts = Contact::factory().recycle(&company).count(2).create().await?;
    for contact in [&contacts[0], &contacts[0], &contacts[1]] {
        create!(AutoReplyRun {
            company_id: company.id,
            auto_reply: &auto_reply,
            contact: contact
        })
        .await?;
    }
    let theirs = AutoReply::factory().create().await?;

    app.get(format!("/{}/auto-replies", company.slug))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("auto_replies.0.runs_count", 3)
        .equals(&format!("contact_counts.{}", auto_reply.id), 2);
    app.get(format!("/{}/auto-replies/{}", company.slug, auto_reply.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("AutoReplies/Show")
        .has_count("runs.data", 3)
        .equals("contacts", 2);
    app.get(format!("/{}/auto-replies/{}", company.slug, theirs.id))
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}

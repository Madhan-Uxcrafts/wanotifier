use app::models::{Company, Conversation, MediaFile, MessageContent, QuickReply, Role, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn managers_save_quick_replies_with_a_unique_shortcut(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let url = format!("/{}/quick-replies", company.slug);
    let form =
        |shortcut: &str| json!({ "shortcut": shortcut, "content": { "type": "text", "body": "  We open at 9.  " } });

    app.post(&url)
        .acting_as(&user)
        .json(form("Hours"))
        .await
        .assert_redirect_to(&url);
    let reply = QuickReply::query().first_or_fail().await?;
    assert_eq!(reply.shortcut, "hours");
    assert_eq!(reply.content, MessageContent::text("We open at 9."));

    app.post(&url)
        .acting_as(&user)
        .json(form("hours"))
        .await
        .assert_invalid(&["shortcut"]);
    app.post(&url)
        .acting_as(&user)
        .json(form("two words"))
        .await
        .assert_invalid(&["shortcut"]);
    app.put(format!("{url}/{}", reply.id))
        .acting_as(&user)
        .json(form("hours"))
        .await
        .assert_valid(&[]);
    app.delete(format!("{url}/{}", reply.id))
        .acting_as(&user)
        .await
        .assert_redirect_to(&url);
    app.assert_database_count("quick_replies", 0).await;

    Ok(())
}

#[laravel::test]
async fn agents_use_quick_replies_but_only_their_companys(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let conversation = Conversation::factory().recycle(&company).create().await?;
    QuickReply::factory().recycle(&company).create().await?;
    let theirs = QuickReply::factory().create().await?;

    app.get(format!("/{}/conversations/{}", company.slug, conversation.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("quick_replies", 1);
    app.post(format!("/{}/quick-replies", company.slug))
        .acting_as(&user)
        .json(json!({ "shortcut": "x", "content": { "type": "text", "body": "Hi" } }))
        .await
        .assert_forbidden();

    let admin = User::factory().member_of(&company, Role::Admin).create().await?;
    app.delete(format!("/{}/quick-replies/{}", company.slug, theirs.id))
        .acting_as(&admin)
        .await
        .assert_not_found();

    let file = MediaFile::factory().create().await?;
    app.post(format!("/{}/quick-replies", company.slug))
        .acting_as(&admin)
        .json(json!({ "shortcut": "photo", "content": { "type": "image", "media_id": file.id } }))
        .await
        .assert_invalid(&["content.media_id"]);

    Ok(())
}

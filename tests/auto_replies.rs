use app::models::{AutoReply, Company, MatchType, Role, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn auto_replies_can_be_created_and_paused(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;

    app.post(format!("/{}/auto-replies", company.slug))
        .acting_as(&user)
        .json(json!({
            "keyword": "price",
            "match_type": "contains",
            "reply": "Our price list: https://example.com/prices",
            "active": true,
        }))
        .await
        .assert_redirect_to(format!("/{}/auto-replies", company.slug));

    let auto_reply = AutoReply::first_where(AutoReply::keyword.eq("price"))
        .await?
        .expect("the auto-reply was saved");
    assert_eq!(auto_reply.match_type, MatchType::Contains);
    assert!(auto_reply.active);

    app.put(format!("/{}/auto-replies/{}", company.slug, auto_reply.id))
        .acting_as(&user)
        .json(json!({
            "keyword": "price",
            "match_type": "exact",
            "reply": "Our price list: https://example.com/prices",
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
        .json(json!({ "keyword": "", "match_type": "exact", "reply": "" }))
        .await
        .assert_invalid(&["keyword", "reply"]);

    Ok(())
}

use app::models::{Company, Contact, Role, Tag, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn tags_need_a_known_color(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;

    app.post(format!("/{}/tags", company.slug))
        .acting_as(&user)
        .json(json!({ "name": "VIP", "color": "neon" }))
        .await
        .assert_invalid(&["color"]);

    app.post(format!("/{}/tags", company.slug))
        .from(&format!("/{}/tags", company.slug))
        .acting_as(&user)
        .json(json!({ "name": "VIP", "color": "amber" }))
        .await
        .assert_redirect_to(format!("/{}/tags", company.slug));

    app.assert_database_has("tags", json!({ "name": "VIP", "color": "amber" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn contacts_can_be_tagged_and_filtered_by_tag(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let vip = Tag::factory().recycle(&company).create().await?;
    Contact::factory().recycle(&company).create().await?;

    app.post(format!("/{}/contacts", company.slug))
        .acting_as(&user)
        .json(json!({ "first_name": "Asha Rao", "phone": "+91 98765 43210", "tag_ids": [vip.id] }))
        .await
        .assert_redirect_to(format!("/{}/contacts", company.slug));

    assert_eq!(vip.contacts().count().await?, 1);

    app.get(format!("/{}/contacts?tags[]={}", company.slug, vip.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("contacts.data", 1)
        .equals("contacts.data.0.name", "Asha Rao");

    Ok(())
}

use app::models::{Contact, Tag, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn tags_need_a_known_color(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/tags")
        .acting_as(&user)
        .json(json!({ "name": "VIP", "color": "neon" }))
        .await
        .assert_invalid(&["color"]);

    app.post("/tags")
        .acting_as(&user)
        .json(json!({ "name": "VIP", "color": "amber" }))
        .await
        .assert_redirect_to("/tags");

    app.assert_database_has("tags", json!({ "name": "VIP", "color": "amber" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn contacts_can_be_tagged_and_filtered_by_tag(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let vip = Tag::factory().create().await?;
    Contact::factory().create().await?;

    app.post("/contacts")
        .acting_as(&user)
        .json(json!({ "name": "Asha Rao", "phone": "+91 98765 43210", "tag_ids": [vip.id] }))
        .await
        .assert_redirect_to("/contacts");

    assert_eq!(vip.contacts().count().await?, 1);

    app.get(format!("/contacts?tag={}", vip.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("contacts.data", 1)
        .equals("contacts.data.0.name", "Asha Rao");

    Ok(())
}

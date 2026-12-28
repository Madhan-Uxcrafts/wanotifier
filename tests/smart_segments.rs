use app::jobs::SendMessage;
use app::models::{
    Campaign, Company, Contact, ContactAttribute, ContactList, MessageTemplate, Role, SmartSegment, Tag, User,
};
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;

#[laravel::test]
async fn previews_combine_and_with_or_conditions(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let vip = Tag::factory().recycle(&company).create().await?;
    let contacts = Contact::factory().count(4).recycle(&company).create().await?;
    list.contacts().attach([&contacts[0], &contacts[1]]).await?;
    vip.contacts().attach(&contacts[0]).await?;
    create!(ContactAttribute {
        contact: &contacts[2],
        name: "city",
        value: "Pune"
    })
    .await?;
    Contact::factory().create().await?;

    let in_list = json!({ "field": "list", "operator": "equals", "value": list.id.to_string() });
    let not_vip = json!({ "field": "tag", "operator": "not_equals", "value": vip.id.to_string() });
    let from_pune = json!({ "field": "attribute", "attribute": "city", "operator": "starts_with", "value": "Pu" });
    let not_pune = json!({ "field": "attribute", "attribute": "city", "operator": "not_equals", "value": "Pune" });

    for (filters, count) in [
        (json!([{ "conditions": [in_list] }]), 2),
        (json!([{ "conditions": [in_list, not_vip] }]), 1),
        (
            json!([{ "conditions": [in_list, not_vip] }, { "conditions": [from_pune] }]),
            2,
        ),
        (json!([{ "conditions": [not_pune] }]), 3),
    ] {
        app.post(format!("/{}/smart-segments/preview", company.slug))
            .acting_as(&user)
            .json(json!({ "filters": filters }))
            .await
            .assert_ok()
            .assert_json(json!({ "count": count }));
    }

    Ok(())
}

#[laravel::test]
async fn segments_need_a_short_unique_name_and_a_condition(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let filters = json!([{ "conditions": [{ "field": "tag", "operator": "equals", "value": "1" }] }]);

    app.post(format!("/{}/smart-segments", company.slug))
        .acting_as(&user)
        .json(json!({ "name": "VIPs", "filters": filters }))
        .await
        .assert_redirect_to(format!("/{}/smart-segments", company.slug));
    app.post(format!("/{}/smart-segments", company.slug))
        .acting_as(&user)
        .json(json!({ "name": "VIPs", "filters": filters }))
        .await
        .assert_invalid(&["name"]);
    app.post(format!("/{}/smart-segments", company.slug))
        .acting_as(&user)
        .json(json!({ "name": "A name longer than twenty five", "filters": [] }))
        .await
        .assert_invalid(&["name", "filters"]);

    let segment = SmartSegment::query().first_or_fail().await?;
    app.put(format!("/{}/smart-segments/{}", company.slug, segment.id))
        .acting_as(&user)
        .json(json!({ "name": "VIPs", "filters": filters }))
        .await
        .assert_redirect_to(format!("/{}/smart-segments", company.slug));

    Ok(())
}

#[laravel::test]
async fn a_broadcast_reaches_segment_contacts_once(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let vip = Tag::factory().recycle(&company).create().await?;
    let contacts = Contact::factory().count(3).recycle(&company).create().await?;
    list.contacts().attach(&contacts[0]).await?;
    vip.contacts().attach([&contacts[0], &contacts[1]]).await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;

    app.post(format!("/{}/smart-segments", company.slug))
        .acting_as(&user)
        .json(json!({
            "name": "VIPs",
            "filters": [{ "conditions": [{ "field": "tag", "operator": "equals", "value": vip.id.to_string() }] }],
        }))
        .await
        .assert_redirect();
    let segment = SmartSegment::query().first_or_fail().await?;

    app.post(format!("/{}/campaigns", company.slug))
        .acting_as(&user)
        .json(json!({
            "title": "Diwali",
            "message_template_id": template.id,
            "body_params": ["{name}"],
            "contact_list_ids": [list.id],
            "smart_segment_ids": [segment.id],
        }))
        .await
        .assert_redirect();
    let campaign = Campaign::query().first_or_fail().await?;
    app.post(format!("/{}/campaigns/{}/launch", company.slug, campaign.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    queue.assert_pushed_times::<SendMessage>(2);

    Ok(())
}

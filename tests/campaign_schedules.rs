use app::actions::campaigns::{launch, launch_due, queue_forgotten};
use app::console::run_broadcasts;
use app::jobs::{QueueBroadcast, SendMessage};
use app::models::{
    Campaign, Company, CompanyStatus, Contact, ContactList, MessageTemplate, Role, Tag, TemplateSend, TemplateStatus,
    User, WhatsAppAccount,
};
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

#[laravel::test]
async fn a_broadcast_is_scheduled_in_the_companys_timezone(app: Application) -> laravel::Result<()> {
    let company = company_in("Asia/Kolkata").await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let (template, list) = template_and_list(&company).await?;
    app.travel_to("2026-12-29T00:00:00Z".parse::<Timestamp>()?);
    let input = |scheduled_for: &str| {
        json!({
            "title": "Diwali",
            "message_template_id": template.id,
            "body_params": ["{first_name|there}"],
            "contact_list_ids": [list.id],
            "scheduled_for": scheduled_for,
        })
    };

    // It is 05:30 in India by now...
    for wrong in ["2026-12-29T05:00", "tomorrow"] {
        app.post(format!("/{}/campaigns", company.slug))
            .acting_as(&user)
            .json(input(wrong))
            .await
            .assert_invalid(&["scheduled_for"]);
    }
    app.post(format!("/{}/campaigns", company.slug))
        .acting_as(&user)
        .json(input("2026-12-29T09:00"))
        .await
        .assert_redirect();

    let campaign = Campaign::query().first_or_fail().await?;
    assert_eq!(campaign.scheduled_at, Some("2026-12-29T03:30:00Z".parse()?));
    assert_eq!(campaign.user_id, Some(user.id));
    app.get(format!("/{}/campaigns/{}/edit", company.slug, campaign.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("saved.scheduled_for", "2026-12-29T09:00")
        .equals("saved.contact_list_ids", json!([list.id]))
        .equals("timezone", "Asia/Kolkata");

    Ok(())
}

#[laravel::test]
async fn managers_choose_the_companys_timezone(app: Application) -> laravel::Result<()> {
    let company = company_in("UTC").await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let settings = format!("/{}/company-settings", company.slug);

    app.put(&settings)
        .acting_as(&user)
        .json(json!({ "timezone": "Mars/Olympus" }))
        .await
        .assert_invalid(&["timezone"]);
    app.put(&settings)
        .acting_as(&user)
        .json(json!({ "timezone": "Asia/Kolkata" }))
        .await
        .assert_redirect_to(format!("{settings}/edit"));
    app.get(format!("{settings}/edit"))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("timezone", "Asia/Kolkata");

    Ok(())
}

#[laravel::test]
async fn a_scheduled_broadcast_starts_once_when_it_is_due(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    let company = company_in("UTC").await?;
    let campaign = scheduled(&company).await?;

    run_broadcasts().await?;
    app.assert_database_count("messages", 0).await;

    // Whoever joins or leaves the list before the start counts...
    let list = campaign.contact_lists().first_or_fail().await?;
    list.contacts()
        .attach(&Contact::factory().count(2).recycle(&company).create().await?)
        .await?;
    update!(Contact::query().filter(Contact::id.eq(list.contacts().first_or_fail().await?.id)) { subscribed: false })
        .await?;

    app.travel(2.hours());
    let (first, second, third) = tokio::join!(launch_due(), launch_due(), launch_due());
    first?;
    second?;
    third?;
    run_broadcasts().await?;

    queue.assert_pushed_times::<SendMessage>(2);
    app.assert_database_count("messages", 2).await;
    assert_eq!(TemplateSend::query().sum(TemplateSend::messages).await?, Some(2));
    let campaign = Campaign::find_or_fail(campaign.id).await?;
    assert!(campaign.is_launched());
    assert_eq!(campaign.launch_error, None);
    assert_eq!(campaign.unqueued_since, None);

    Ok(())
}

#[laravel::test]
async fn sending_now_and_the_schedule_cannot_both_send(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    let company = company_in("UTC").await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let campaign = scheduled(&company).await?;
    app.travel(2.hours());

    // Both loaded the broadcast before either of them launched it...
    let (now, due) = tokio::join!(launch(&campaign, Some(&user)), launch(&campaign, None));

    assert!(now.is_ok() != due.is_ok());
    queue.assert_pushed_times::<SendMessage>(1);
    app.assert_database_count("messages", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_broadcast_can_be_moved_or_cancelled_until_it_starts(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    let company = company_in("UTC").await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let campaign = scheduled(&company).await?;
    let uri = format!("/{}/campaigns/{}", company.slug, campaign.id);
    let tomorrow = (laravel::now() + 1.day()).in_tz("UTC")?.format("%Y-%m-%dT%H:%M");
    let input = json!({
        "title": "Moved",
        "message_template_id": campaign.message_template_id,
        "body_params": ["{name}"],
        "contact_list_ids": [campaign.contact_lists().first_or_fail().await?.id],
        "scheduled_for": tomorrow,
    });

    app.put(&uri)
        .acting_as(&user)
        .json(input.clone())
        .await
        .assert_redirect_to(&uri);
    app.travel(2.hours());
    launch_due().await?;
    // A scheduler that saw the earlier time must not send it either...
    assert!(launch(&campaign, None).await.is_err());
    app.assert_database_count("messages", 0).await;

    app.delete(format!("{uri}/schedule"))
        .acting_as(&user)
        .await
        .assert_redirect_to(&uri);
    app.travel(2.days());
    launch_due().await?;
    app.assert_database_count("messages", 0).await;

    app.post(format!("{uri}/launch"))
        .acting_as(&user)
        .await
        .assert_redirect_to(&uri);
    queue.assert_pushed_times::<SendMessage>(1);

    // Nothing about it changes once it was sent...
    app.put(&uri)
        .acting_as(&user)
        .json(json!({ "title": "Too late", "message_template_id": input["message_template_id"], "body_params": ["Hi"], "contact_list_ids": input["contact_list_ids"] }))
        .await
        .assert_redirect_to(&uri);
    app.delete(format!("{uri}/schedule"))
        .acting_as(&user)
        .await
        .assert_redirect_to(&uri);
    app.get(format!("{uri}/edit"))
        .acting_as(&user)
        .await
        .assert_redirect_to(&uri);
    let campaign = Campaign::find_or_fail(campaign.id).await?;
    assert_eq!(campaign.title, "Moved");
    assert!(campaign.is_launched());

    Ok(())
}

#[laravel::test]
async fn a_scheduled_broadcast_that_cannot_start_says_why(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();

    for problem in ["connected", "approved", "limit", "suspended", "match"] {
        let company = company_in("UTC").await?;
        let user = User::factory().member_of(&company, Role::Admin).create().await?;
        let campaign = scheduled(&company).await?;
        let mut changed = company.clone();
        match problem {
            "connected" => {
                WhatsAppAccount::query()
                    .filter(WhatsAppAccount::company_id.eq(company.id))
                    .delete()
                    .await?;
            }
            "approved" => {
                update!(MessageTemplate::query().filter(MessageTemplate::company_id.eq(company.id)) {
                    status: TemplateStatus::Rejected
                })
                .await?;
            }
            "limit" => {
                update!(changed {
                    daily_template_limit: 0
                })
                .await?;
            }
            "suspended" => {
                update!(changed {
                    status: CompanyStatus::Suspended
                })
                .await?;
            }
            _ => {
                update!(Contact::query().filter(Contact::company_id.eq(company.id)) { subscribed: false }).await?;
            }
        }

        app.travel(2.hours());
        launch_due().await?;

        let failed = Campaign::find_or_fail(campaign.id).await?;
        let error = failed.launch_error.clone().unwrap_or_default();
        assert!(error.contains(problem), "{problem}: {error}");
        assert!(!failed.is_launched());

        // It isn't sent by surprise once the problem is gone, but someone can still send it...
        if problem == "limit" {
            update!(changed {
                daily_template_limit: 10
            })
            .await?;
            launch_due().await?;
            app.assert_database_count("messages", 0).await;

            let uri = format!("/{}/campaigns/{}", company.slug, campaign.id);
            app.get(&uri)
                .acting_as(&user)
                .await
                .assert_inertia()
                .equals("campaign.launch_error", error);
            app.post(format!("{uri}/launch")).acting_as(&user).await;
            let sent = Campaign::find_or_fail(campaign.id).await?;
            assert!(sent.is_launched() && sent.launch_error.is_none());
            queue.assert_pushed_times::<SendMessage>(1);
            app.assert_database_count("messages", 1).await;
            sent.delete().await?;
        }
    }
    queue.assert_pushed_times::<SendMessage>(1);

    Ok(())
}

#[laravel::test]
async fn one_companys_problem_does_not_hold_up_the_others(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    let suspended = company_in("UTC").await?;
    let blocked = scheduled(&suspended).await?;
    update!(Company::query().filter(Company::id.eq(suspended.id)) { status: CompanyStatus::Suspended }).await?;
    let healthy = scheduled(&company_in("UTC").await?).await?;

    app.travel(2.hours());
    launch_due().await?;

    assert!(!Campaign::find_or_fail(blocked.id).await?.is_launched());
    assert!(Campaign::find_or_fail(healthy.id).await?.is_launched());
    queue.assert_pushed_times::<SendMessage>(1);

    Ok(())
}

#[laravel::test]
async fn messages_that_never_reached_the_queue_are_queued_later(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = company_in("UTC").await?;
    let campaign = scheduled(&company).await?;
    app.travel(2.hours());
    launch_due().await?;
    queue.assert_pushed_times::<QueueBroadcast>(1);

    // The process stopped before the job was saved, and there is no rush to assume so...
    queue_forgotten().await?;
    queue.assert_pushed_times::<QueueBroadcast>(1);
    app.travel(2.hours());
    queue_forgotten().await?;
    queue_forgotten().await?;
    queue.assert_pushed_times::<QueueBroadcast>(2);

    let campaign = Campaign::find_or_fail(campaign.id).await?;
    let starts_at = laravel::now().timestamp();
    app.job(QueueBroadcast {
        campaign: campaign.clone(),
        starts_at,
        retry: true,
    })
    .await
    .assert_succeeded();
    queue.assert_pushed_times::<SendMessage>(1);
    let campaign = Campaign::find_or_fail(campaign.id).await?;
    assert_eq!(campaign.unqueued_since, None);

    // Another job for the same messages has nothing left to do...
    app.job(QueueBroadcast {
        campaign,
        starts_at,
        retry: true,
    })
    .await
    .assert_succeeded();
    queue.assert_pushed_times::<SendMessage>(1);

    Ok(())
}

#[laravel::test]
async fn tags_narrow_down_whom_a_broadcast_reaches(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    let company = company_in("UTC").await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let (template, list) = template_and_list(&company).await?;
    let vip = Tag::factory().recycle(&company).create().await?;
    let recent = Tag::factory().recycle(&company).create().await?;
    let contacts = Contact::factory().count(4).recycle(&company).create().await?;
    list.contacts().attach(&contacts).await?;
    vip.contacts().attach([&contacts[0], &contacts[1]]).await?;
    recent.contacts().attach([&contacts[1], &contacts[2]]).await?;
    let outside = Contact::factory().recycle(&company).create().await?;
    vip.contacts().attach(&outside).await?;
    let unsubscribed = Contact::factory().unsubscribed().recycle(&company).create().await?;
    list.contacts().attach(&unsubscribed).await?;
    vip.contacts().attach(&unsubscribed).await?;

    // The list also holds the contact that `template_and_list` made...
    for (included, excluded, count) in [
        (vec![], vec![], 5),
        (vec![vip.id], vec![], 2),
        (vec![vip.id, recent.id], vec![], 3),
        (vec![], vec![recent.id], 3),
        (vec![vip.id], vec![recent.id], 1),
    ] {
        app.post(format!("/{}/campaigns/audience", company.slug))
            .acting_as(&user)
            .json(json!({
                "contact_list_ids": [list.id],
                "included_tag_ids": included,
                "excluded_tag_ids": excluded,
            }))
            .await
            .assert_ok()
            .assert_json(json!({ "count": count }));
    }

    app.post(format!("/{}/campaigns", company.slug))
        .acting_as(&user)
        .json(json!({
            "title": "VIPs",
            "message_template_id": template.id,
            "body_params": ["{name}"],
            "contact_list_ids": [list.id],
            "included_tag_ids": [vip.id],
            "excluded_tag_ids": [recent.id],
        }))
        .await
        .assert_redirect();

    // Losing a tag would widen the audience, so it stays until the broadcast is sent...
    app.delete(format!("/{}/tags/{}", company.slug, recent.id))
        .acting_as(&user)
        .await;
    app.assert_model_exists(&recent).await;

    let campaign = Campaign::query().first_or_fail().await?;
    app.post(format!("/{}/campaigns/{}/launch", company.slug, campaign.id))
        .acting_as(&user)
        .await;
    queue.assert_pushed_times::<SendMessage>(1);
    queue.assert_pushed_where::<SendMessage>(|job| job.message.contact_id == contacts[0].id);

    app.delete(format!("/{}/tags/{}", company.slug, recent.id))
        .acting_as(&user)
        .await;
    app.assert_model_missing(&recent).await;

    Ok(())
}

#[laravel::test]
async fn a_tag_cannot_be_both_included_and_left_out(app: Application) -> laravel::Result<()> {
    let company = company_in("UTC").await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let (template, list) = template_and_list(&company).await?;
    let tag = Tag::factory().recycle(&company).create().await?;

    app.post(format!("/{}/campaigns", company.slug))
        .acting_as(&user)
        .json(json!({
            "title": "VIPs",
            "message_template_id": template.id,
            "body_params": ["{name}"],
            "contact_list_ids": [list.id],
            "included_tag_ids": [tag.id],
            "excluded_tag_ids": [tag.id],
        }))
        .await
        .assert_invalid(&["excluded_tag_ids"]);

    Ok(())
}

async fn company_in(timezone: &str) -> laravel::Result<Company> {
    let company = create!(Company::factory() { timezone: timezone }).await?;
    create!(WhatsAppAccount::factory() { company: &company }).await?;

    Ok(company)
}

/// An approved template, and a list with one contact.
async fn template_and_list(company: &Company) -> laravel::Result<(MessageTemplate, ContactList)> {
    let template = MessageTemplate::factory().approved().recycle(company).create().await?;
    let list = ContactList::factory().recycle(company).create().await?;
    list.contacts()
        .attach(&Contact::factory().recycle(company).create().await?)
        .await?;

    Ok((template, list))
}

/// A broadcast to one contact, an hour from now.
async fn scheduled(company: &Company) -> laravel::Result<Campaign> {
    let (template, list) = template_and_list(company).await?;
    let campaign = create!(Campaign {
        company: company,
        title: "Diwali",
        message_template: &template,
        body_params: vec!["{name}".to_owned()],
        scheduled_at: laravel::now() + 1.hour(),
    })
    .await?;
    campaign.contact_lists().attach(&list).await?;

    Ok(campaign)
}

use app::jobs::{QueueBroadcast, SendMessage};
use app::models::{
    Campaign, Company, Contact, ContactList, Conversation, Direction, Message, MessageStatus, MessageTemplate, Role,
    TemplateSend, User, WhatsAppAccount,
};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_broadcast_that_does_not_fit_sends_nothing(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    let company = company_with_limit(2).await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let campaign = broadcast_to(&company, 3).await?;

    launch(&app, &company, &user, &campaign).await.assert_redirect();

    queue.assert_nothing_pushed();
    app.assert_database_count("messages", 0).await;
    app.assert_database_count("template_sends", 0).await;
    assert!(!Campaign::find_or_fail(campaign.id).await?.is_launched());

    app.command(&format!("companies:limit {} 3", company.slug))
        .await
        .assert_successful();
    launch(&app, &company, &user, &campaign).await.assert_redirect();
    queue.assert_pushed_times::<SendMessage>(3);

    Ok(())
}

#[laravel::test]
async fn deleting_a_broadcast_does_not_win_back_the_allowance(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    let company = company_with_limit(3).await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let first = broadcast_to(&company, 2).await?;
    let second = broadcast_to(&company, 2).await?;

    launch(&app, &company, &user, &first).await;
    app.delete(format!("/{}/campaigns/{}", company.slug, first.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    app.assert_database_count("messages", 0).await;

    app.get(format!("/{}/campaigns/{}", company.slug, second.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("sends_left", 1)
        .equals("daily_limit", 3);
    launch(&app, &company, &user, &second).await;
    queue.assert_pushed_times::<SendMessage>(2);

    // The allowance comes back a day after it was used...
    let mut used = TemplateSend::query().first_or_fail().await?;
    update!(used {
        created_at: laravel::now() - 25.hours()
    })
    .await?;
    launch(&app, &company, &user, &second).await;
    queue.assert_pushed_times::<SendMessage>(4);

    Ok(())
}

#[laravel::test]
async fn one_companys_sends_never_use_up_anothers_limit(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    for _ in 0..2 {
        let company = company_with_limit(2).await?;
        let user = User::factory().member_of(&company, Role::Admin).create().await?;
        launch(&app, &company, &user, &broadcast_to(&company, 2).await?).await;
    }

    queue.assert_pushed_times::<SendMessage>(4);

    Ok(())
}

#[laravel::test]
async fn single_templates_count_but_replies_do_not(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    let company = company_with_limit(1).await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;
    let conversation = create!(Conversation::factory() { last_inbound_at: laravel::now() })
        .recycle(&company)
        .await?;
    let replies = format!("/{}/conversations/{}/replies", company.slug, conversation.id);
    let input = json!({ "message_template_id": template.id, "body_params": ["Asha"] });

    app.post(&replies)
        .acting_as(&agent)
        .json(input.clone())
        .await
        .assert_redirect();
    app.post(&replies)
        .acting_as(&agent)
        .json(input.clone())
        .await
        .assert_invalid(&["message_template_id"]);
    app.post(format!(
        "/{}/contacts/{}/template-messages",
        company.slug, conversation.contact_id
    ))
    .acting_as(&agent)
    .json(input)
    .await
    .assert_invalid(&["message_template_id"]);

    app.post(&replies)
        .acting_as(&agent)
        .json(json!({ "body": "Happy to help" }))
        .await
        .assert_redirect();
    queue.assert_pushed_times::<SendMessage>(2);
    queue.assert_pushed_where::<SendMessage>(|job| job.queue() == "default" && job.message.body == "Happy to help");

    Ok(())
}

#[laravel::test]
async fn broadcasts_are_spread_out_and_wait_for_the_previous_one(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    let company = company_with_limit(100).await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;

    for _ in 0..2 {
        launch(&app, &company, &user, &broadcast_to(&company, 11).await?).await;
    }

    // Ten a second, so the first broadcast takes 1.1 seconds and the second one starts after it...
    let until = Company::find_or_fail(company.id)
        .await?
        .broadcasting_until
        .expect("the broadcasts were scheduled");
    let left = until.duration_since(laravel::now().timestamp()).as_secs_f64();
    assert!((1.5..=2.2).contains(&left), "{left}");
    queue.assert_not_pushed_where::<SendMessage>(|job| job.queue() != "broadcasts");

    let other = company_with_limit(100).await?;
    let user = User::factory().member_of(&other, Role::Admin).create().await?;
    launch(&app, &other, &user, &broadcast_to(&other, 1).await?).await;
    let until = Company::find_or_fail(other.id).await?.broadcasting_until.expect("sent");
    assert!(until.duration_since(laravel::now().timestamp()).as_secs_f64() < 0.5);

    Ok(())
}

#[laravel::test]
async fn a_message_that_was_sent_is_never_sent_again(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let company = company_with_limit(1).await?;
    let message = create!(Message {
        company: &company,
        contact: Contact::factory().recycle(&company),
        direction: Direction::Outbound,
        body: "Hello",
        status: MessageStatus::Sent,
    })
    .await?;

    app.job(SendMessage { message }).await.assert_succeeded();
    http.assert_nothing_sent();

    Ok(())
}

async fn company_with_limit(limit: i64) -> laravel::Result<Company> {
    let company = create!(Company::factory() { daily_template_limit: limit }).await?;
    create!(WhatsAppAccount::factory() { company: &company }).await?;

    Ok(company)
}

async fn broadcast_to(company: &Company, contacts: usize) -> laravel::Result<Campaign> {
    let list = ContactList::factory().recycle(company).create().await?;
    let contacts = Contact::factory().count(contacts).recycle(company).create().await?;
    list.contacts().attach(&contacts).await?;

    let campaign = create!(Campaign::factory() { body_params: vec!["{name}".to_owned()] })
        .recycle(company)
        .await?;
    campaign.contact_lists().attach(&list).await?;

    Ok(campaign)
}

async fn launch(app: &Application, company: &Company, user: &User, campaign: &Campaign) -> TestResponse {
    app.post(format!("/{}/campaigns/{}/launch", company.slug, campaign.id))
        .acting_as(user)
        .await
}

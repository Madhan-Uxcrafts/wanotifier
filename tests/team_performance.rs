use app::actions::assignments::{self, Assignee};
use app::actions::inbox;
use app::models::{Campaign, Company, Contact, Conversation, Direction, Message, MessageStatus, Role, Team, User};
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

#[laravel::test]
async fn the_report_counts_what_people_did(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    app.travel_to("2026-12-10T19:00:00Z".parse::<Timestamp>()?);
    let company = create!(Company::factory() { timezone: "Asia/Kolkata" }).await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let contact = Contact::factory().recycle(&company).create().await?;
    let mut conversation = inbox::receive(&contact).await?;
    assignments::assign(&mut conversation, Assignee::person(agent.id), None).await?;

    // Ten minutes later it's 00:40 on the 11th in India...
    app.travel(10.minutes());
    for _ in 0..2 {
        app.post(format!("/{}/conversations/{}/replies", company.slug, conversation.id))
            .acting_as(&agent)
            .json(json!({ "body": "How can I help?" }))
            .await
            .assert_redirect();
    }
    assignments::assign(&mut conversation, Assignee::person(owner.id), Some(&agent)).await?;

    // An automatic message, a broadcast and one that failed are nobody's work...
    let campaign = Campaign::factory().recycle(&company).create().await?;
    for (user_id, campaign_id, status) in [
        (None, None, MessageStatus::Sent),
        (Some(agent.id), Some(campaign.id), MessageStatus::Sent),
        (Some(agent.id), None, MessageStatus::Failed),
    ] {
        create!(Message {
            company_id: company.id,
            contact: &contact,
            user_id: user_id,
            campaign_id: campaign_id,
            direction: Direction::Outbound,
            body: "Hello",
            status: status,
        })
        .await?;
    }

    let report = format!("/{}/reports/team", company.slug);
    app.get(format!("{report}?from=2026-12-11&to=2026-12-11&member={}", agent.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Reports/Team")
        .has_count("report.members", 1)
        .equals("report.members.0.messages", 2)
        .equals("report.members.0.chats", 1)
        .equals("report.members.0.first_replies", 1)
        .equals("report.members.0.first_reply_seconds", 600)
        .equals("report.members.0.assigned", 1)
        .equals("report.members.0.passed_on", 1)
        .equals("report.hours.0", 2)
        .satisfies("report.hours", |hours: Vec<i64>| {
            hours.len() == 24 && hours.iter().sum::<i64>() == 2
        });
    app.get(format!("{report}?from=2026-12-10&to=2026-12-10"))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("report.members", 2)
        .equals("report.total.messages", 0)
        .equals("report.total.first_reply_seconds", json!(null));

    Ok(())
}

#[laravel::test]
async fn the_report_can_be_about_one_team(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let left = User::factory().create().await?;
    let team = Team::factory().recycle(&company).create().await?;
    team.users().attach(&agent).await?;
    let conversation = Conversation::factory().recycle(&company).create().await?;
    for user in [&owner, &agent, &left] {
        create!(Message {
            company_id: company.id,
            contact_id: conversation.contact_id,
            user: user,
            direction: Direction::Outbound,
            body: "Hello",
            status: MessageStatus::Sent,
        })
        .await?;
    }
    let report = format!("/{}/reports/team", company.slug);

    // Three people answered in one chat, one of whom has left...
    app.get(&report)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("report.members", 3)
        .equals("report.total.messages", 3)
        .equals("report.total.chats", 1)
        .satisfies("report.members", |members: Vec<serde_json::Value>| {
            members
                .iter()
                .all(|member| (member["former"] == true) == (member["id"] == left.id))
        });
    app.get(format!("{report}?team={}", team.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("report.members", 1)
        .equals("report.members.0.id", agent.id)
        .equals("report.total.messages", 1);

    Ok(())
}

#[laravel::test]
async fn only_managers_see_their_own_companys_report(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let other = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let stranger = User::factory().member_of(&other, Role::Owner).create().await?;
    let their_team = Team::factory().recycle(&other).create().await?;
    let report = format!("/{}/reports/team", company.slug);

    app.get(&report).acting_as(&agent).await.assert_status(403);
    app.get(&report).acting_as(&stranger).await.assert_status(404);
    app.get(format!("{report}?team={}&member={}", their_team.id, stranger.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("filters.team", json!(null))
        .equals("filters.member", json!(null))
        .has_count("report.members", 2);

    Ok(())
}

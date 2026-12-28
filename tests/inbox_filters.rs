use app::actions::assignments::{self, Assignee};
use app::models::{
    ChatAccess, Company, Contact, ContactList, Conversation, Direction, Message, MessageStatus, Role, Tag, Team, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;

async fn message(conversation: &Conversation, body: &str) -> laravel::Result<Message> {
    create!(Message {
        company_id: conversation.company_id,
        contact_id: conversation.contact_id,
        direction: Direction::Inbound,
        body: body,
        status: MessageStatus::Received,
    })
    .await
}

/// The chats that the inbox shows for a query, without an order.
async fn found(app: &Application, company: &Company, user: &User, query: &str) -> Vec<i64> {
    let mut ids = Vec::new();
    app.get(format!("/{}/conversations?{query}", company.slug))
        .acting_as(user)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies("conversations.data", |chats: Vec<serde_json::Value>| {
            ids = chats.iter().filter_map(|chat| chat["id"].as_i64()).collect();
            true
        });
    ids.sort_unstable();

    ids
}

#[laravel::test]
async fn filters_work_together(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let team = Team::factory().recycle(&company).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let tag = Tag::factory().recycle(&company).create().await?;
    let mut chats = Vec::new();
    for _ in 0..3 {
        chats.push(Conversation::factory().recycle(&company).create().await?);
    }
    let ids: Vec<i64> = chats.iter().map(|chat| chat.id).collect();
    assignments::assign(&mut chats[0], Assignee::person(user.id), None).await?;
    assignments::assign(&mut chats[1], Assignee::team(team.id), None).await?;
    let first = Contact::find_or_fail(chats[0].contact_id).await?;
    let second = Contact::find_or_fail(chats[1].contact_id).await?;
    first.contact_lists().attach(&list).await?;
    first.tags().attach(&tag).await?;
    second.tags().attach(&tag).await?;

    for (query, expected) in [
        (String::new(), &ids[..]),
        ("view=mine".to_owned(), &ids[..1]),
        ("view=unassigned".to_owned(), &ids[1..]),
        (format!("member={}", user.id), &ids[..1]),
        (format!("team={}", team.id), &ids[1..2]),
        (format!("list={}", list.id), &ids[..1]),
        (format!("tag={}", tag.id), &ids[..2]),
        (format!("tag={}&view=unassigned", tag.id), &ids[1..2]),
        (format!("list={}&team={}", list.id, team.id), &[]),
    ] {
        assert_eq!(found(&app, &company, &user, &query).await, expected, "{query}");
    }

    app.get(format!(
        "/{}/conversations?view=unassigned&tag={}",
        company.slug, tag.id
    ))
    .acting_as(&user)
    .await
    .assert_inertia()
    .equals("filters.view", "unassigned")
    .equals("filters.tag", tag.id)
    .equals("filters.team", json!(null))
    .equals("counts.unassigned", 2);

    Ok(())
}

#[laravel::test]
async fn searching_looks_inside_the_messages_a_member_may_see(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let other = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory().agent_with(&company, ChatAccess::Own).create().await?;
    let ours = Conversation::factory().recycle(&company).create().await?;
    let theirs = Conversation::factory().recycle(&other).create().await?;
    message(&ours, "Where is my Parcel?").await?;
    message(&ours, "Hello again").await?;
    message(&theirs, "My parcel is late").await?;

    app.get(format!("/{}/conversations?search=parcel", company.slug))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("conversations.data", 1)
        .equals("conversations.data.0.contact.messages.0.body", "Where is my Parcel?");
    assert_eq!(found(&app, &company, &owner, "search=refund").await, [0_i64; 0]);
    assert_eq!(found(&app, &company, &owner, "search=100%25").await, [0_i64; 0]);
    assert_eq!(found(&app, &company, &agent, "search=parcel").await, [0_i64; 0]);

    Ok(())
}

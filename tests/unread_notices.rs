use app::actions::assignments::{self, Assignee};
use app::actions::{inbox, unread_notices};
use app::mail::UnreadChats;
use app::models::{
    ChatAccess, Company, CompanyStatus, Contact, Conversation, Direction, Membership, Message, MessageStatus, Role,
    User,
};
use laravel::mail::{self, MailFake};
use laravel::model::{create, joined, update};
use laravel::testing::prelude::*;

async fn write(contact: &Contact) -> laravel::Result<Conversation> {
    create!(Message {
        company_id: contact.company_id,
        contact: contact,
        direction: Direction::Inbound,
        body: "Is anyone there?",
        status: MessageStatus::Received,
    })
    .await?;

    inbox::receive(contact).await
}

async fn wants_email_after(company: &Company, user: &User, minutes: i32) -> laravel::Result<()> {
    company
        .users()
        .update_join_row(
            user,
            joined!(Membership {
                unread_email_minutes: Some(minutes)
            }),
        )
        .await
        .map(|_| ())
}

fn names(mail: &MailFake) -> Vec<Vec<String>> {
    mail.queued::<UnreadChats>()
        .iter()
        .map(|queued| queued.mailable().chats.iter().map(|chat| chat.name.clone()).collect())
        .collect()
}

#[laravel::test]
async fn one_email_covers_every_chat_that_waited_long_enough_and_never_repeats(
    app: Application,
) -> laravel::Result<()> {
    let mail = mail::fake();
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    User::factory().member_of(&company, Role::Agent).create().await?;
    wants_email_after(&company, &user, 30).await?;
    let first = Contact::factory().recycle(&company).create().await?;
    let second = Contact::factory().recycle(&company).create().await?;
    write(&first).await?;
    write(&first).await?;
    write(&second).await?;

    app.travel(29.minutes());
    unread_notices::send_due().await?;
    mail.assert_queued_times::<UnreadChats>(0);

    app.travel(2.minutes());
    unread_notices::send_due().await?;
    unread_notices::send_due().await?;
    mail.assert_queued_times::<UnreadChats>(1);
    mail.assert_queued_to::<UnreadChats>(&user);
    mail.assert_queued_where::<UnreadChats>(|queued| {
        let chats = &queued.mailable().chats;
        chats.len() == 2
            && chats[0].messages == 2
            && chats[1].messages == 1
            && queued.html().is_some_and(|html| html.contains("2 unread messages"))
    });

    // A new message is news again, but only once it has waited too...
    write(&second).await?;
    unread_notices::send_due().await?;
    mail.assert_queued_times::<UnreadChats>(1);
    app.travel(31.minutes());
    unread_notices::send_due().await?;
    assert_eq!(names(&mail)[1..], [vec![second.name.clone()]]);

    Ok(())
}

#[laravel::test]
async fn read_closed_and_hidden_chats_are_left_out(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let company = Company::factory().create().await?;
    let user = User::factory().agent_with(&company, ChatAccess::Own).create().await?;
    wants_email_after(&company, &user, 15).await?;
    let mut contacts = Vec::new();
    for _ in 0..3 {
        contacts.push(Contact::factory().recycle(&company).create().await?);
    }
    write(&contacts[0]).await?;
    let mut read = write(&contacts[1]).await?;
    let mut own = write(&contacts[2]).await?;
    assignments::assign(&mut read, Assignee::person(user.id), None).await?;
    assignments::assign(&mut own, Assignee::person(user.id), None).await?;
    app.get(format!("/{}/conversations/{}", company.slug, read.id))
        .acting_as(&user)
        .await
        .assert_ok();

    app.travel(20.minutes());
    unread_notices::send_due().await?;
    assert_eq!(names(&mail), [vec![contacts[2].name.clone()]]);

    Ok(())
}

#[laravel::test]
async fn suspended_companies_and_unconfirmed_people_get_no_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let mut suspended = Company::factory().create().await?;
    let user = User::factory().member_of(&suspended, Role::Agent).create().await?;
    wants_email_after(&suspended, &user, 15).await?;
    write(&Contact::factory().recycle(&suspended).create().await?).await?;
    update!(suspended {
        status: CompanyStatus::Suspended
    })
    .await?;

    let company = Company::factory().create().await?;
    let unconfirmed = User::factory()
        .unverified()
        .member_of(&company, Role::Agent)
        .create()
        .await?;
    wants_email_after(&company, &unconfirmed, 15).await?;
    write(&Contact::factory().recycle(&company).create().await?).await?;

    app.travel(20.minutes());
    unread_notices::send_due().await?;
    mail.assert_queued_times::<UnreadChats>(0);

    Ok(())
}

#[laravel::test]
async fn members_choose_their_own_emails(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let url = format!("/{}/chat-notifications", company.slug);

    app.put(&url)
        .acting_as(&user)
        .json(json!({ "unread_email_minutes": 7 }))
        .await
        .assert_invalid(&["unread_email_minutes"]);
    for minutes in [json!(60), json!(null)] {
        app.put(&url)
            .acting_as(&user)
            .json(json!({ "unread_email_minutes": minutes }))
            .await
            .assert_redirect_to(format!("{url}/edit"));
        app.get(format!("{url}/edit"))
            .acting_as(&user)
            .await
            .assert_inertia()
            .component("ChatNotifications/Edit")
            .equals("unread_email_minutes", minutes);
    }

    Ok(())
}

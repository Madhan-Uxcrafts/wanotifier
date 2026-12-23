use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{Contact, Conversation, ConversationStatus, Message, MessageTemplate, User};

const THREAD_LENGTH: u64 = 200;

#[laravel::query]
pub struct InboxFilters {
    #[validate(one_of(["open", "mine", "closed", "all"]))]
    view: Option<String>,
    #[default]
    #[validate(max_length(100))]
    search: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StartConversation {
    #[validate(required, exists(Contact::id))]
    contact_id: i64,
}

#[laravel::input(fills = Conversation)]
#[validate(authenticated)]
pub struct ConversationForm {
    status: ConversationStatus,
    #[validate(exists(User::id))]
    assigned_user_id: Option<u64>,
}

pub async fn index(user: Authenticated<User>, Query(filters): Query<InboxFilters>) -> laravel::Result<Page> {
    let view = filters.view.unwrap_or_else(|| "open".to_owned());
    let open = Conversation::status.eq(ConversationStatus::Open);

    let mut conversations = Conversation::query()
        .with(Conversation::contact.with((Contact::tags, Contact::latest_message)))
        .with(Conversation::assigned_user);

    conversations = match view.as_str() {
        "open" => conversations.filter(open.clone()),
        "mine" => conversations
            .filter(open.clone())
            .filter(Conversation::assigned_user_id.eq(user.id)),
        "closed" => conversations.filter(Conversation::status.eq(ConversationStatus::Closed)),
        _ => conversations,
    };

    if !filters.search.is_empty() {
        conversations = conversations.has_where(
            Conversation::contact,
            Contact::name.contains(&filters.search) | Contact::phone.contains(&filters.search),
        );
    }

    let conversations = conversations
        .order_by(Conversation::last_message_at.desc())
        .paginate(30)
        .await?
        .with_query_string();

    let counts = props! {
        open => Conversation::query().filter(open.clone()).count().await?,
        mine => Conversation::query()
            .filter(open.clone())
            .filter(Conversation::assigned_user_id.eq(user.id))
            .count()
            .await?,
        unread => Conversation::query().filter(open).filter(Conversation::unread.eq(true)).count().await?,
    };

    Ok(inertia::render(
        "Inbox/Index",
        props! { conversations, counts => counts, view, search => filters.search },
    ))
}

pub async fn store(Valid(input): Valid<StartConversation>) -> laravel::Result<Redirect> {
    let conversation = Conversation::first_or_create(
        Conversation::contact_id.eq(input.contact_id),
        create!(Conversation {
            last_message_at: laravel::now(),
            ..
        }),
    )
    .await?;

    Ok(redirect!(show, &conversation))
}

pub async fn show(mut conversation: Conversation) -> laravel::Result<Page> {
    if conversation.unread {
        update!(conversation { unread: false }).await?;
    }

    let contact = Contact::find_or_fail(conversation.contact_id).await?;
    let tags = contact.tags().get().await?;

    let messages: Vec<Message> = Message::query()
        .filter(Message::contact_id.eq(contact.id))
        .with(Message::user)
        .order_by(Message::id.desc())
        .limit(THREAD_LENGTH)
        .get()
        .await?
        .into_iter()
        .rev()
        .collect();

    let templates = MessageTemplate::query()
        .filter(MessageTemplate::is_approved())
        .order_by(MessageTemplate::name)
        .get()
        .await?;
    let users = User::query().order_by(User::name).get().await?;
    let can_send_text = conversation.can_send_text();

    Ok(inertia::render(
        "Inbox/Show",
        props! { conversation, contact, tags, messages, templates, users, can_send_text },
    ))
}

pub async fn update(
    mut conversation: Conversation,
    Valid(input): Valid<ConversationForm>,
) -> laravel::Result<Redirect> {
    let closing = input.status == ConversationStatus::Closed && conversation.status == ConversationStatus::Open;

    update!(conversation { ..input }).await?;

    if closing {
        inertia::flash("success", "Conversation closed.")?;
        return Ok(redirect!(index));
    }

    Ok(redirect!(show, &conversation))
}

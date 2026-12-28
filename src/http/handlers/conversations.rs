use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::chatbots;
use crate::models::{
    Company, Contact, ContactAttribute, Conversation, ConversationStatus, MediaFile, Message, MessageTemplate,
    QuickReply, ReceivedContent, User,
};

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
    #[validate(required, exists(Contact::id, filter = Contact::company_id.eq(route::<Company>())))]
    contact_id: i64,
}

#[laravel::input(fills = Conversation)]
#[validate(authenticated)]
pub struct ConversationForm {
    status: ConversationStatus,
    assigned_user_id: Option<u64>,
}

pub async fn index(
    company: Company,
    user: Authenticated<User>,
    Query(filters): Query<InboxFilters>,
) -> laravel::Result<Page> {
    let view = filters.view.unwrap_or_else(|| "open".to_owned());
    let open = Conversation::status.eq(ConversationStatus::Open);

    let mut conversations = company
        .conversations()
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
        open => company.conversations().filter(open.clone()).count().await?,
        mine => company.conversations()
            .filter(open.clone())
            .filter(Conversation::assigned_user_id.eq(user.id))
            .count()
            .await?,
        unread => company.conversations().filter(open).filter(Conversation::unread.eq(true)).count().await?,
    };

    Ok(inertia::render(
        "Inbox/Index",
        props! { conversations, counts => counts, view, search => filters.search },
    ))
}

pub async fn store(company: Company, Valid(input): Valid<StartConversation>) -> laravel::Result<Redirect> {
    let conversation = Conversation::first_or_create(
        Conversation::contact_id.eq(input.contact_id),
        create!(Conversation {
            company: &company,
            last_message_at: laravel::now(),
            ..
        }),
    )
    .await?;

    Ok(redirect!(show, &company, &conversation))
}

pub async fn show(company: Company, mut conversation: Conversation) -> laravel::Result<Page> {
    if conversation.unread {
        update!(conversation { unread: false }).await?;
    }

    let contact = Contact::find_or_fail(conversation.contact_id).await?;
    let tags = contact.tags().get().await?;

    let messages: Vec<Message> = company
        .messages()
        .filter(Message::contact_id.eq(contact.id))
        .with(Message::user)
        .order_by(Message::id.desc())
        .limit(THREAD_LENGTH)
        .get()
        .await?
        .into_iter()
        .rev()
        .collect();

    let templates = company
        .message_templates()
        .filter(MessageTemplate::is_approved())
        .order_by(MessageTemplate::name)
        .get()
        .await?;
    let quick_replies = company.quick_replies().order_by(QuickReply::shortcut).get().await?;

    let mut media_ids: Vec<i64> = messages.iter().filter_map(media_of).collect();
    media_ids.extend(templates.iter().filter_map(|template| template.header_media_id));
    media_ids.extend(quick_replies.iter().filter_map(|reply| Some(reply.content.media()?.0)));
    let media = media_in(company.id, media_ids).await?;

    let users = company.users().query().order_by(User::name).get().await?;
    let can_send_text = conversation.can_send_text();
    let answering_bot = chatbots::answering(contact.id).await?;

    Ok(inertia::render(
        "Inbox/Show",
        props! {
            conversation, contact, tags, messages, media, templates, quick_replies, users, can_send_text,
            answering_bot,
            attribute_names => ContactAttribute::names_for(company.id).await?,
        },
    ))
}

pub async fn update(
    company: Company,
    mut conversation: Conversation,
    Valid(input): Valid<ConversationForm>,
) -> laravel::Result<Redirect> {
    if let Some(user_id) = input.assigned_user_id
        && conversation.assigned_user_id != Some(user_id)
        && !company.users().query().filter(User::id.eq(user_id)).exists().await?
    {
        invalid!(assigned_user_id => "Choose someone who works in this company.");
    }

    let closing = input.status == ConversationStatus::Closed && conversation.status == ConversationStatus::Open;

    update!(conversation { ..input }).await?;

    if closing {
        inertia::flash("success", "Conversation closed.")?;
        return Ok(redirect!(index, &company));
    }

    Ok(redirect!(show, &company, &conversation))
}

/// The company's files with these IDs, for pages that show content by its file ID.
pub(super) async fn media_in(company_id: i64, ids: Vec<i64>) -> laravel::Result<Vec<MediaFile>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    MediaFile::query()
        .filter(MediaFile::company_id.eq(company_id))
        .filter(MediaFile::id.is_in(ids))
        .get()
        .await
}

/// The file a message shows, whether we sent it or the contact did.
fn media_of(message: &Message) -> Option<i64> {
    match (&message.content, &message.received) {
        (Some(content), _) => content.media().map(|(id, _)| id),
        (None, Some(ReceivedContent::Media { media_id, .. })) => *media_id,
        _ => message.template_header_media_id,
    }
}

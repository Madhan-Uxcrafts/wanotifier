use laravel::auth::Authenticated;
use laravel::db::{self, Builder};
use laravel::inertia::{self, Page, props};
use laravel::model::{FoundOrCreated, create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::actions::assignments::{self, Assignee, CannotAssign};
use crate::actions::chatbots;
use crate::http::handlers::contacts::{lists_in, tags_in, username_contains};
use crate::jobs::MarkAsRead;
use crate::models::{
    ChatAccess, Company, Contact, ContactAttribute, ContactList, Conversation, ConversationAssignment,
    ConversationPolicy, ConversationStatus, Direction, InboxSetting, MediaFile, Message, MessageTemplate, QuickReply,
    ReceivedContent, Tag, Team, User,
};

const THREAD_LENGTH: u64 = 200;
/// The index that makes searching messages fast needs at least this many characters.
const SHORTEST_MESSAGE_SEARCH: usize = 3;

pub(super) const HIDDEN_CHAT: &str =
    "This contact already has a chat that you can't see. Ask a manager to assign it to you.";

#[laravel::query]
pub struct InboxFilters {
    #[validate(one_of(["open", "mine", "unassigned", "closed", "all"]))]
    view: Option<String>,
    member: Option<u64>,
    team: Option<i64>,
    list: Option<i64>,
    tag: Option<i64>,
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

#[laravel::input]
#[validate(authorize(ConversationPolicy::view, route))]
pub struct ConversationForm {
    status: ConversationStatus,
    assigned_user_id: Option<u64>,
    assigned_team_id: Option<i64>,
}

impl InboxFilters {
    fn apply(&self, conversations: Builder<Conversation>, company_id: i64, user_id: u64) -> Builder<Conversation> {
        let open = Conversation::status.eq(ConversationStatus::Open);

        let conversations = match self.view.as_deref().unwrap_or("open") {
            "open" => conversations.filter(open),
            "mine" => conversations.filter(open & Conversation::assigned_user_id.eq(user_id)),
            "unassigned" => conversations.filter(open & Conversation::assigned_user_id.is_null()),
            "closed" => conversations.filter(Conversation::status.eq(ConversationStatus::Closed)),
            _ => conversations,
        };

        conversations
            .when_some(self.member, |query, id| {
                query.filter(Conversation::assigned_user_id.eq(id))
            })
            .when_some(self.team, |query, id| {
                query.filter(Conversation::assigned_team_id.eq(id))
            })
            .when_some(self.list, |query, id| {
                query.has_where(
                    Conversation::contact,
                    Contact::contact_lists.exists_where(ContactList::id.eq(id)),
                )
            })
            .when_some(self.tag, |query, id| {
                query.has_where(Conversation::contact, Contact::tags.exists_where(Tag::id.eq(id)))
            })
            .when(!self.search.is_empty(), |query| {
                let contacts = Contact::query()
                    .filter(Contact::company_id.eq(company_id))
                    .filter(
                        Contact::name.contains(&self.search)
                            | Contact::phone.contains(&self.search)
                            | username_contains(&self.search),
                    )
                    .select_column(Contact::id);
                if !self.searches_messages() {
                    return query.filter(Conversation::contact_id.is_in(contacts));
                }

                // With an OR instead of the union, PostgreSQL takes minutes for a word that many messages have...
                let writers = Message::query()
                    .filter(Message::company_id.eq(company_id) & Message::body.contains(&self.search))
                    .select_column(Message::contact_id);

                query.filter(Conversation::contact_id.is_in(db::union_all([contacts, writers])))
            })
    }

    fn searches_messages(&self) -> bool {
        self.search.chars().count() >= SHORTEST_MESSAGE_SEARCH
    }
}

pub async fn index(
    company: Company,
    user: Authenticated<User>,
    Query(filters): Query<InboxFilters>,
) -> laravel::Result<Page> {
    let visible = Conversation::visible_to(&user, company.id).await?;
    let conversations = || company.conversations().filter(visible.clone());

    let mut page = filters
        .apply(conversations(), company.id, user.id)
        .with(Conversation::contact.with((Contact::tags, Contact::latest_message)))
        .with((Conversation::assigned_user, Conversation::assigned_team));
    if filters.searches_messages() {
        page = page.with(Conversation::contact.with(Contact::messages.query(|messages| {
            messages
                .filter(Message::body.contains(&filters.search))
                .order_by(Message::id.desc())
                .limit(1)
        })));
    }
    let page = page
        .order_by(Conversation::last_message_at.desc())
        .order_by(Conversation::id.desc())
        .paginate(30)
        .await?
        .with_query_string();

    let open = || conversations().filter(Conversation::status.eq(ConversationStatus::Open));
    let counts = props! {
        open => open().count().await?,
        mine => open().filter(Conversation::assigned_user_id.eq(user.id)).count().await?,
        unassigned => open().filter(Conversation::assigned_user_id.is_null()).count().await?,
        unread => open().filter(Conversation::unread.eq(true)).count().await?,
    };

    Ok(inertia::render(
        "Inbox/Index",
        props! {
            conversations => page,
            counts => counts,
            users => company.users().query().order_by(User::name).get().await?,
            teams => company.teams().order_by(Team::name).get().await?,
            lists => lists_in(company.id).await?,
            tags => tags_in(company.id).await?,
            auto_assigns => InboxSetting::of(company.id).await?.is_assigning(),
            filters => props! {
                view => filters.view.unwrap_or_else(|| "open".to_owned()),
                search => filters.search,
                member => filters.member,
                team => filters.team,
                list => filters.list,
                tag => filters.tag,
            },
        },
    ))
}

pub async fn store(
    company: Company,
    user: Authenticated<User>,
    Valid(input): Valid<StartConversation>,
) -> laravel::Result<Redirect> {
    let contact = Contact::find_or_fail(input.contact_id).await?;
    if has_hidden_chat(&contact, &user).await? {
        inertia::flash("error", HIDDEN_CHAT)?;
        return Ok(Redirect::back());
    }

    let conversation = conversation_with(&contact, &user).await?;

    Ok(redirect!(show, &company, &conversation))
}

/// Whether the contact has a chat that the user may not see.
pub(super) async fn has_hidden_chat(contact: &Contact, user: &User) -> laravel::Result<bool> {
    match Conversation::first_where(Conversation::contact_id.eq(contact.id)).await? {
        Some(conversation) => is_hidden(&conversation, user).await,
        None => Ok(false),
    }
}

/// The contact's chat, started if there is none. An agent who doesn't see every chat gets the new one, or they couldn't
/// open it. Check `has_hidden_chat` first.
pub(super) async fn conversation_with(contact: &Contact, user: &User) -> laravel::Result<Conversation> {
    let conversation = Conversation::first_or_create(
        Conversation::contact_id.eq(contact.id),
        create!(Conversation {
            company_id: contact.company_id,
            last_message_at: laravel::now(),
            ..
        }),
    )
    .found_or_created()
    .await?;

    match conversation {
        FoundOrCreated::Created(mut conversation) => {
            if user.chat_access_in(contact.company_id).await? != Some(ChatAccess::All) {
                assignments::assign(&mut conversation, Assignee::person(user.id), Some(user)).await?;
            }

            Ok(conversation)
        }
        FoundOrCreated::Found(conversation) => Ok(conversation),
    }
}

pub async fn show(
    company: Company,
    user: Authenticated<User>,
    mut conversation: Conversation,
) -> laravel::Result<Page> {
    user.authorize(ConversationPolicy::view, &conversation).await?;

    if conversation.unread {
        update!(conversation {
            unread: false,
            read_at: laravel::now(),
        })
        .await?;
        send_read_receipt(&conversation).await?;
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

    let assignments = ConversationAssignment::query()
        .filter(ConversationAssignment::conversation_id.eq(conversation.id))
        .with((
            ConversationAssignment::user,
            ConversationAssignment::from_user,
            ConversationAssignment::to_user,
            ConversationAssignment::from_team,
            ConversationAssignment::to_team,
        ))
        .order_by(ConversationAssignment::id.desc())
        .limit(THREAD_LENGTH)
        .get()
        .await?;

    let teams = company.teams().order_by(Team::name).get().await?;
    let users = company.users().query().order_by(User::name).get().await?;
    let can_send_text = conversation.can_send_text();
    let answering_bot = chatbots::answering(contact.id).await?;

    Ok(inertia::render(
        "Inbox/Show",
        props! {
        answering_bot, assignments, can_send_text, contact, conversation, media, messages, quick_replies, tags, teams, templates, users,
                attribute_names => ContactAttribute::names_for(company.id).await?,
            },
    ))
}

async fn send_read_receipt(conversation: &Conversation) -> laravel::Result<()> {
    if !InboxSetting::of(conversation.company_id).await?.sends_read_receipts {
        return Ok(());
    }

    let latest = Message::query()
        .filter(Message::contact_id.eq(conversation.contact_id) & Message::direction.eq(Direction::Inbound))
        .order_by(Message::id.desc())
        .first()
        .await?;
    if let Some(message) = latest {
        MarkAsRead { message }.dispatch().await?;
    }

    Ok(())
}

pub async fn update(
    company: Company,
    user: Authenticated<User>,
    mut conversation: Conversation,
    Valid(input): Valid<ConversationForm>,
) -> laravel::Result<Redirect> {
    let closing = input.status == ConversationStatus::Closed && conversation.is_open();
    let to = Assignee {
        user_id: input.assigned_user_id,
        team_id: input.assigned_team_id,
    };

    match assignments::assign(&mut conversation, to, Some(&*user)).await {
        Err(error) if error.is::<CannotAssign>() => {
            if error.downcast_ref() == Some(&CannotAssign::UnknownTeam) {
                invalid!(assigned_team_id => error.to_string());
            }
            invalid!(assigned_user_id => error.to_string());
        }
        result => result?,
    }

    if closing {
        update!(conversation {
            status: input.status,
            waiting_since: None::<Timestamp>,
        })
        .await?;
        inertia::flash("success", "Conversation closed.")?;

        return Ok(redirect!(index, &company));
    }
    update!(conversation { status: input.status }).await?;

    if is_hidden(&conversation, &user).await? {
        inertia::flash("success", "Conversation passed on.")?;

        return Ok(redirect!(index, &company));
    }

    Ok(redirect!(show, &company, &conversation))
}

async fn is_hidden(conversation: &Conversation, user: &User) -> laravel::Result<bool> {
    let access = ConversationPolicy::view(user, conversation).await?;

    Ok(!access.allowed())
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

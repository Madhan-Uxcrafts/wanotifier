pub mod activations;
pub mod copies;
pub mod drafts;
pub mod exports;
pub mod imports;
pub mod matches;
pub mod publications;
pub mod rehearsals;
pub mod sessions;

use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::actions::chatbots::{checks, live_version, results};
use crate::http::handlers::conversations::media_in;
use crate::models::chatbot_flow::Reference;
use crate::models::{
    Chatbot, ChatbotSession, Company, ContactAttribute, ContactList, Flow, MediaFile, MessageTemplate, SessionStatus,
    Tag, User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct ChatbotForm {
    #[validate(required, max_length(100))]
    name: String,
}

#[laravel::query]
pub struct SessionFilters {
    #[validate(one_of(["running", "waiting", "sleeping", "calling", "paused", "finished", "handed_over", "taken_over", "timed_out", "stopped", "failed"]))]
    status: Option<String>,
}

#[derive(Serialize)]
struct Row {
    #[serde(flatten)]
    chatbot: Chatbot,
    has_changes: bool,
    totals: results::Totals,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let totals = results::totals(company.id).await?;
    let chatbots: Vec<Row> = company
        .chatbots()
        .with(Chatbot::live_version)
        .order_by(Chatbot::id)
        .get()
        .await?
        .into_iter()
        .map(|chatbot| Row {
            has_changes: has_changes(&chatbot),
            totals: totals.get(&chatbot.id).copied().unwrap_or_default(),
            chatbot,
        })
        .collect();

    Ok(inertia::render("Chatbots/Index", props! { chatbots }))
}

pub async fn store(company: Company, Valid(input): Valid<ChatbotForm>) -> laravel::Result<Redirect> {
    let chatbot = create!(Chatbot {
        company: &company,
        name: input.name,
        draft: Flow::default(),
    })
    .await?;

    Ok(redirect!(edit, &company, &chatbot))
}

/// The results of a chatbot.
pub async fn show(company: Company, chatbot: Chatbot, Query(filters): Query<SessionFilters>) -> laravel::Result<Page> {
    let mut sessions = chatbot.chatbot_sessions().with(ChatbotSession::contact);
    if let Some(status) = &filters.status {
        let status: SessionStatus = serde_json::from_value(serde_json::Value::String(status.clone()))?;
        sessions = sessions.filter(ChatbotSession::status.eq(status));
    }
    let sessions = sessions
        .order_by(ChatbotSession::id.desc())
        .paginate(30)
        .await?
        .with_query_string();

    let steps = results::by_step(&chatbot).await?;
    let problems = results::problems(&chatbot).await?;
    let totals = results::totals(company.id)
        .await?
        .remove(&chatbot.id)
        .unwrap_or_default();
    let flow = match live_version(chatbot.id).await? {
        Some(version) => (*version.flow).clone(),
        None => (*chatbot.draft).clone(),
    };

    Ok(inertia::render(
        "Chatbots/Show",
        props! { chatbot, sessions, steps, problems, totals, flow, status => filters.status },
    ))
}

pub async fn edit(company: Company, mut chatbot: Chatbot) -> laravel::Result<Page> {
    chatbot.load(Chatbot::live_version).await?;
    let flow: Flow = (*chatbot.draft).clone();
    let has_changes = has_changes(&chatbot);
    let issues = Box::pin(checks::issues(&chatbot, &flow)).await?;

    let templates = company
        .message_templates()
        .filter(MessageTemplate::is_approved())
        .order_by(MessageTemplate::name)
        .get()
        .await?;
    let mut media_ids: Vec<i64> = templates
        .iter()
        .filter_map(|template| template.header_media_id)
        .collect();
    media_ids.extend(flow.references().into_iter().filter_map(|reference| match reference {
        Reference::File(id) => Some(id),
        _ => None,
    }));
    let media: Vec<MediaFile> = media_in(company.id, media_ids).await?;

    let others: Vec<Chatbot> = company
        .chatbots()
        .filter(Chatbot::id.ne(chatbot.id))
        .order_by(Chatbot::name)
        .get()
        .await?;

    Ok(inertia::render(
        "Chatbots/Edit",
        props! {
            chatbot, flow, has_changes, issues, templates, media, others,
            tags => company.tags().order_by(Tag::name).get().await?,
            lists => company.contact_lists().order_by(ContactList::name).get().await?,
            users => company.users().query().order_by(User::name).get().await?,
            attribute_names => ContactAttribute::names_for(company.id).await?,
        },
    ))
}

pub async fn update(
    company: Company,
    mut chatbot: Chatbot,
    Valid(input): Valid<ChatbotForm>,
) -> laravel::Result<Redirect> {
    update!(chatbot { name: input.name }).await?;
    inertia::flash("success", "Chatbot renamed.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, chatbot: Chatbot) -> laravel::Result<Redirect> {
    chatbot.delete().await?;
    inertia::flash("success", "Chatbot deleted.")?;

    Ok(redirect!(index, &company))
}

/// Whether the draft differs from what is live. Load `live_version` first.
fn has_changes(chatbot: &Chatbot) -> bool {
    chatbot
        .live_version
        .as_ref()
        .is_none_or(|version| *version.flow != *chatbot.draft)
}

/// Reads JSON exactly as it was sent. Typed input would turn blank texts into missing ones and trim the rest.
fn exact<T: DeserializeOwned>(request: &Request) -> laravel::Result<T> {
    let body = request.content().or_abort(400)?;
    if body.len() > crate::actions::chatbots::transfer::MAX_BYTES {
        return Err(laravel::abort(413));
    }

    serde_json::from_slice(&body).map_err(|_| laravel::abort(422))
}

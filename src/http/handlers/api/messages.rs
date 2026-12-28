use laravel::db::Condition;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use super::contacts::valid_phone;
use crate::actions::contacts::{ContactDetails, save};
use crate::actions::inbox::{self, MissingDetail};
use crate::actions::sending_limits::LimitReached;
use crate::actions::templates;
use crate::http::resources::MessageResource;
use crate::models::{ApiKey, Contact, Conversation, Message, MessageSource, MessageTemplate, WhatsAppAccount};

/// Holds either `text` or `template`.
#[laravel::input]
#[validate(anyone)]
pub struct MessageInput {
    /// A phone number, or the WhatsApp user ID of a contact.
    #[validate(required, regex(r"\A(\+?[0-9][0-9 ()-]{6,24}|[A-Z]{2}\.[A-Za-z0-9.]{1,140})\z"))]
    to: String,
    #[validate(max_length(4096))]
    text: Option<String>,
    template: Option<TemplateInput>,
}

#[laravel::input]
pub struct TemplateInput {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(max_length(20))]
    language: Option<String>,
    #[serde(default)]
    #[validate(max_items(20), each(required, max_length(1024)))]
    variables: Vec<String>,
}

enum To {
    Phone(String),
    UserId(String),
}

impl To {
    fn matches(&self) -> Condition {
        match self {
            To::Phone(phone) => Contact::phone.eq(phone),
            To::UserId(id) => Contact::wa_user_id.eq(id),
        }
    }
}

pub async fn show(key: Authenticated<ApiKey>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    let message = Message::first_where(Message::company_id.eq(key.company_id) & Message::id.eq(id))
        .await?
        .or_abort(404)?;

    Ok(Json(json!({ "data": MessageResource::from(&message) })))
}

pub async fn store(key: Authenticated<ApiKey>, Valid(input): Valid<MessageInput>) -> laravel::Result<Response> {
    let to = if input.to.contains('.') {
        To::UserId(input.to)
    } else {
        To::Phone(valid_phone("to", &input.to)?)
    };
    if !WhatsAppAccount::query()
        .filter(WhatsAppAccount::company_id.eq(key.company_id))
        .exists()
        .await?
    {
        laravel::abort!(409, "Connect WhatsApp before sending messages.");
    }

    let message = match (input.text, input.template) {
        (Some(text), None) => send_text(key.company_id, &to, &text).await?,
        (None, Some(template)) => send_template(key.company_id, to, template).await?,
        _ => invalid!(text => "Send either text or a template."),
    };

    Ok(Json(json!({ "data": MessageResource::from(&message) }))
        .with_status(StatusCode::ACCEPTED)
        .into_response())
}

async fn send_text(company_id: i64, to: &To, text: &str) -> laravel::Result<Message> {
    let contact = Contact::query()
        .with(Contact::conversation)
        .filter(Contact::company_id.eq(company_id) & to.matches())
        .first()
        .await?;
    let conversation = contact
        .as_ref()
        .and_then(|contact| contact.conversation.as_ref().cloned());

    let (Some(contact), Some(mut conversation)) = (contact, conversation.filter(Conversation::can_send_text)) else {
        invalid!(text => "This contact hasn't written in the last 24 hours, so WhatsApp only allows a template.");
    };

    let message = inbox::send_text(&contact, text, MessageSource::Api).await?;
    conversation.record_outbound().await?;

    Ok(message)
}

async fn send_template(company_id: i64, to: To, input: TemplateInput) -> laravel::Result<Message> {
    let template = MessageTemplate::query()
        .filter(MessageTemplate::company_id.eq(company_id))
        .filter(MessageTemplate::name.eq(&input.name))
        .filter(MessageTemplate::is_approved())
        .when_some(input.language, |query, language| {
            query.filter(MessageTemplate::language.eq(language))
        })
        .first()
        .await?;
    let Some(template) = template else {
        invalid!("template.name" => "There is no approved template with this name and language.");
    };
    if input.variables.len() != template.variable_count() {
        invalid!("template.variables" => format!("This template needs {} variable values.", template.variable_count()));
    }

    if !templates::needs_only_variables(&template).await? {
        invalid!("template.name" => "This template needs a header file or button values, which the API can't fill in.");
    }

    let contact = match to {
        To::Phone(phone) => {
            let details = ContactDetails {
                phone,
                ..ContactDetails::default()
            };

            save(company_id, &details).await?.0
        }
        To::UserId(_) => match Contact::first_where(Contact::company_id.eq(company_id) & to.matches()).await? {
            Some(contact) => contact,
            None => invalid!(to => "None of your contacts has this WhatsApp user ID."),
        },
    };
    if !contact.subscribed {
        invalid!(to => "This contact is unsubscribed.");
    }

    match Box::pin(inbox::send_template(
        &contact,
        &template,
        input.variables,
        MessageSource::Api,
    ))
    .await
    {
        Err(error) if error.is::<MissingDetail>() => invalid!("template.variables" => error.to_string()),
        Err(error) if error.is::<LimitReached>() => laravel::abort!(429, "{error}"),
        result => result,
    }
}

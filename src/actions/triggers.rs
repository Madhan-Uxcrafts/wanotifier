use std::collections::HashSet;

use laravel::db::{self, Json};
use laravel::model::{create, row};
use laravel::prelude::*;
use serde_json::Value;

use crate::actions::contacts::{self, ContactDetails};
use crate::actions::sending_limits::{self, LimitReached};
use crate::actions::templates;
use crate::jobs::QueueTriggered;
use crate::models::{
    Company, Contact, ContactList, Direction, Message, MessageStatus, MessageTemplate, RecipientResult, TemplateStatus,
    Trigger, TriggerAudience, TriggerMapping, TriggerRequest, TriggerRequestStatus, TriggerVariable, WhatsAppAccount,
};
use crate::services::whatsapp::WhatsAppError;

pub const MAX_RECIPIENTS: usize = 100;
const MAX_NAMES: usize = 20;
/// The longest value WhatsApp accepts for a template variable.
const MAX_VALUE: usize = 1024;

#[derive(Debug, thiserror::Error)]
pub enum CannotFire {
    #[error("This notification is switched off.")]
    SwitchedOff,
    #[error("The request must be a JSON object.")]
    NotJson,
    #[error("The template of this notification was deleted or isn't approved by WhatsApp.")]
    TemplateNotApproved,
    #[error("The template has changed and needs other values. Edit the notification.")]
    WrongValues,
    #[error("The template needs a header file or button values, which a notification can't fill in.")]
    NeedsMoreThanVariables,
    #[error("The request names no recipients.")]
    NoRecipients,
    #[error("A request may name at most {MAX_RECIPIENTS} recipients.")]
    TooManyRecipients,
    #[error("The contact or list this notification goes to was deleted.")]
    AudienceDeleted,
}

/// What came of a call to a trigger's URL.
pub struct Fired {
    pub request: TriggerRequest,
    /// Whether an earlier call with the same idempotency key already did the work.
    pub replayed: bool,
    pub status: StatusCode,
}

/// Sends the trigger's template to everyone the request is for, and logs the request. When the request can't be carried
/// out as a whole, nothing is sent or changed, and its idempotency key stays free for another try.
pub async fn fire(trigger: &Trigger, payload: &str, idempotency_key: Option<&str>) -> laravel::Result<Fired> {
    let error = match db::transaction(async |_| Box::pin(accept(trigger, payload, idempotency_key)).await).await {
        Ok((request, replayed)) => {
            let status = match request.status {
                TriggerRequestStatus::Queued => StatusCode::ACCEPTED,
                _ => StatusCode::OK,
            };

            return Ok(Fired {
                request,
                replayed,
                status,
            });
        }
        Err(error) => error,
    };

    let status = if error.is::<LimitReached>() {
        StatusCode::TOO_MANY_REQUESTS
    } else if error.is::<WhatsAppError>() || matches!(error.downcast_ref(), Some(CannotFire::SwitchedOff)) {
        StatusCode::CONFLICT
    } else if error.is::<CannotFire>() {
        StatusCode::UNPROCESSABLE_ENTITY
    } else {
        return Err(error);
    };
    let request = create!(TriggerRequest {
        trigger: trigger,
        payload,
        status: TriggerRequestStatus::Rejected,
        error: error.to_string(),
    })
    .await?;

    Ok(Fired {
        request,
        replayed: false,
        status,
    })
}

async fn accept(
    trigger: &Trigger,
    payload: &str,
    idempotency_key: Option<&str>,
) -> laravel::Result<(TriggerRequest, bool)> {
    // Taking turns within a company keeps two calls with the same key from both going through. The lock comes first,
    // because Postgres also locks the company to add its contacts, and two calls would then wait for each other...
    Company::lock(trigger.company_id).await?;

    if let Some(key) = idempotency_key {
        let earlier = TriggerRequest::query()
            .filter(TriggerRequest::trigger_id.eq(trigger.id))
            .filter(TriggerRequest::idempotency_key.eq(key))
            .first()
            .await?;
        if let Some(request) = earlier {
            return Ok((request, true));
        }
    }

    if !trigger.active {
        return Err(CannotFire::SwitchedOff.into());
    }
    let body = parse(payload, trigger.audience)?;
    WhatsAppAccount::of(trigger.company_id).await?;
    let template = template_of(trigger).await?;

    let mut recipients = match trigger.audience {
        TriggerAudience::Request => named_in(trigger, &body).await?,
        TriggerAudience::Contact => the_contact(trigger, &body).await?,
        TriggerAudience::List => everyone_on_the_list(trigger, &body).await?,
    };
    let queued = i64::try_from(recipients.messages.len())?;
    if queued > 0 {
        sending_limits::reserve(trigger.company_id, queued).await?;
    }

    // A long list only gets counts, not a line for each contact...
    if trigger.audience == TriggerAudience::List {
        recipients.results.clear();
    }
    let request = create!(TriggerRequest {
        trigger: trigger,
        idempotency_key,
        payload,
        status: if queued > 0 {
            TriggerRequestStatus::Queued
        } else {
            TriggerRequestStatus::Skipped
        },
        queued,
        skipped: recipients.skipped,
        results: recipients.results,
    })
    .await?;

    for messages in recipients.messages.chunks(500) {
        let messages = messages.iter().map(|(contact, params)| {
            row!(Message {
                company_id: trigger.company_id,
                contact: contact,
                trigger_request: &request,
                message_template: &template,
                body: template.render(params),
                template_params: Json(params.clone()),
                template_header_media_id: template.header_media_id,
                direction: Direction::Outbound,
                status: MessageStatus::Queued,
            })
        });
        Message::insert(messages).await?;
    }

    if queued > 0 {
        QueueTriggered {
            trigger_request: request.clone(),
            starts_at: laravel::now().timestamp() + trigger.delay_minutes.minutes(),
        }
        .dispatch()
        .await?;
    }

    Ok((request, false))
}

fn parse(payload: &str, audience: TriggerAudience) -> Result<Value, CannotFire> {
    if payload.trim().is_empty() && audience != TriggerAudience::Request {
        return Ok(Value::Object(serde_json::Map::new()));
    }

    match serde_json::from_str(payload) {
        Ok(body @ Value::Object(_)) => Ok(body),
        _ => Err(CannotFire::NotJson),
    }
}

async fn template_of(trigger: &Trigger) -> laravel::Result<MessageTemplate> {
    let template = match trigger.message_template_id {
        Some(id) => MessageTemplate::find(id).await?,
        None => None,
    };
    let template = template
        .filter(|template| template.status == TemplateStatus::Approved)
        .ok_or(CannotFire::TemplateNotApproved)?;
    if template.variable_count() != trigger.variables.len() {
        return Err(CannotFire::WrongValues.into());
    }
    if !templates::needs_only_variables(&template).await? {
        return Err(CannotFire::NeedsMoreThanVariables.into());
    }

    Ok(template)
}

#[derive(Default)]
struct Recipients {
    /// Each contact to write to, with the values of the template's variables.
    messages: Vec<(Contact, Vec<String>)>,
    results: Vec<RecipientResult>,
    skipped: i64,
}

impl Recipients {
    fn skip(&mut self, phone: Option<&str>, reason: impl Into<String>) {
        self.skipped += 1;
        self.results.push(RecipientResult {
            phone: phone.unwrap_or_default().to_owned(),
            skipped: Some(reason.into()),
        });
    }

    /// Queues the message, unless the contact opted out or a value is missing.
    fn add(&mut self, contact: Contact, variables: &[TriggerVariable], person: &Value, body: &Value) {
        if !contact.subscribed {
            return self.skip(contact.phone.as_deref(), "This contact is unsubscribed.");
        }

        match values(variables, &contact, person, body) {
            Ok(params) => {
                self.results.push(RecipientResult {
                    phone: contact.phone.clone().unwrap_or_default(),
                    skipped: None,
                });
                self.messages.push((contact, params));
            }
            Err(position) => self.skip(
                contact.phone.as_deref(),
                format!("There is no value for {{{{{position}}}}}."),
            ),
        }
    }
}

async fn named_in(trigger: &Trigger, body: &Value) -> laravel::Result<Recipients> {
    let people = match trigger.mapping.recipients.as_deref() {
        None | Some("") => vec![body],
        Some(path) => match value_at(body, path) {
            Some(Value::Array(people)) => people.iter().collect(),
            Some(person @ Value::Object(_)) => vec![person],
            _ => Vec::new(),
        },
    };
    if people.is_empty() {
        return Err(CannotFire::NoRecipients.into());
    }
    if people.len() > MAX_RECIPIENTS {
        return Err(CannotFire::TooManyRecipients.into());
    }

    let mut recipients = Recipients::default();
    let mut seen = HashSet::new();
    for person in people {
        let details = match details(&trigger.mapping, person) {
            Ok(details) => details,
            Err((phone, reason)) => {
                recipients.skip(Some(&phone), reason);
                continue;
            }
        };
        if !seen.insert(details.phone.clone()) {
            recipients.skip(Some(&details.phone), "This number is in the request more than once.");
            continue;
        }

        let (contact, _) = Box::pin(contacts::save(trigger.company_id, &details)).await?;
        recipients.add(contact, &trigger.variables, person, body);
    }

    Ok(recipients)
}

async fn the_contact(trigger: &Trigger, body: &Value) -> laravel::Result<Recipients> {
    let id = trigger.contact_id.ok_or(CannotFire::AudienceDeleted)?;
    let contact = Contact::find_or_fail(id).await?;

    let mut recipients = Recipients::default();
    recipients.add(contact, &trigger.variables, body, body);

    Ok(recipients)
}

async fn everyone_on_the_list(trigger: &Trigger, body: &Value) -> laravel::Result<Recipients> {
    let id = trigger.contact_list_id.ok_or(CannotFire::AudienceDeleted)?;
    let contacts = Contact::query()
        .filter(Contact::company_id.eq(trigger.company_id))
        .has_where(Contact::contact_lists, ContactList::id.eq(id))
        .order_by(Contact::id)
        .get()
        .await?;

    let mut recipients = Recipients::default();
    for contact in contacts {
        recipients.add(contact, &trigger.variables, body, body);
    }

    Ok(recipients)
}

/// Reads one recipient, or returns the number as it was sent and what is wrong.
fn details(mapping: &TriggerMapping, person: &Value) -> Result<ContactDetails, (String, String)> {
    let sent = find_text(person, mapping.phone.as_deref()).unwrap_or_default();
    let phone = Contact::normalize_phone(&sent);
    if !Contact::PHONE_DIGITS.contains(&phone.len()) {
        let sent = sent.chars().take(50).collect();
        return Err((
            sent,
            "The phone number is missing or doesn't have 7 to 20 digits.".into(),
        ));
    }

    let names = |path: Option<&str>, longest: usize| {
        let names = find_names(person, path);
        if names.iter().any(|name| name.chars().count() > longest) || names.len() > MAX_NAMES {
            return Err((
                phone.clone(),
                format!("Give at most {MAX_NAMES} lists and tags, with names of at most {longest} characters."),
            ));
        }

        Ok(names)
    };

    Ok(ContactDetails {
        name: find_text(person, mapping.name.as_deref()).map(|name| name.chars().take(255).collect()),
        lists: Some(names(mapping.lists.as_deref(), 255)?),
        tags: Some(names(mapping.tags.as_deref(), 50)?),
        phone,
        ..ContactDetails::default()
    })
}

/// The value of every variable, or the position of the first one that has none.
fn values(
    variables: &[TriggerVariable],
    contact: &Contact,
    person: &Value,
    body: &Value,
) -> Result<Vec<String>, usize> {
    variables
        .iter()
        .enumerate()
        .map(|(index, variable)| {
            let path = variable.path.as_deref();
            let fallback = || {
                let text = variable.fallback.as_deref()?.replace("{name}", &contact.name);

                match &contact.phone {
                    Some(phone) => Some(text.replace("{phone}", phone)),
                    None => (!text.contains("{phone}")).then_some(text),
                }
            };

            find_text(person, path)
                .or_else(|| find_text(body, path))
                .or_else(fallback)
                .map(|value| single_line(&value))
                .filter(|value| !value.is_empty())
                .ok_or(index + 1)
        })
        .collect()
}

/// WhatsApp refuses line breaks, tabs and runs of spaces in a variable...
fn single_line(value: &str) -> String {
    let words: Vec<&str> = value.split_whitespace().collect();

    words.join(" ").chars().take(MAX_VALUE).collect()
}

pub(crate) fn find_text(value: &Value, path: Option<&str>) -> Option<String> {
    text(value_at(value, path.filter(|path| !path.is_empty())?)?)
}

fn find_names(value: &Value, path: Option<&str>) -> Vec<String> {
    let found = path
        .filter(|path| !path.is_empty())
        .and_then(|path| value_at(value, path));

    match found {
        Some(Value::Array(names)) => names.iter().filter_map(text).collect(),
        Some(name) => text(name).into_iter().collect(),
        None => Vec::new(),
    }
}

fn text(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        Value::Bool(value) => value.to_string(),
        _ => return None,
    };

    (!text.is_empty()).then_some(text)
}

/// Follows a path such as `customer.phone` or `items.0.name`.
fn value_at<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(value, |value, key| match value {
        Value::Object(fields) => fields.get(key),
        Value::Array(items) => items.get(key.parse::<usize>().ok()?),
        _ => None,
    })
}

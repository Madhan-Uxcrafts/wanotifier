use laravel::db;
use laravel::model::{FoundOrCreated, create, update};
use serde::Deserialize;

use crate::actions::{campaign_results, inbox, outgoing_webhooks};
use crate::models::{
    AutoReply, Company, Contact, Conversation, Direction, Message, MessageStatus, MessageTemplate, TemplateStatus,
    WhatsAppAccount,
};

/// The envelope Meta posts to the webhook for every WhatsApp Business Account event.
#[derive(Debug, Deserialize)]
pub struct Notification {
    #[serde(default)]
    pub entry: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
pub struct Entry {
    /// The WhatsApp Business account the changes are about.
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub changes: Vec<Change>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "snake_case")]
pub enum Change {
    Messages(MessagesValue),
    MessageTemplateStatusUpdate(TemplateStatusValue),
    #[serde(other)]
    Other,
}

#[derive(Debug, Default, Deserialize)]
pub struct MessagesValue {
    #[serde(default)]
    pub metadata: Metadata,
    #[serde(default)]
    pub contacts: Vec<Profile>,
    #[serde(default)]
    pub messages: Vec<Incoming>,
    #[serde(default)]
    pub statuses: Vec<Status>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Metadata {
    #[serde(default)]
    pub phone_number_id: String,
}

#[derive(Debug, Deserialize)]
pub struct Profile {
    pub wa_id: String,
    pub profile: Option<ProfileName>,
}

#[derive(Debug, Deserialize)]
pub struct ProfileName {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct Incoming {
    pub id: String,
    pub from: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub text: Option<Text>,
    pub button: Option<Text>,
}

#[derive(Debug, Deserialize)]
pub struct Text {
    #[serde(alias = "text")]
    pub body: String,
}

#[derive(Debug, Deserialize)]
pub struct Status {
    pub id: String,
    pub status: String,
    #[serde(default)]
    pub errors: Vec<StatusError>,
}

#[derive(Debug, Deserialize)]
pub struct StatusError {
    pub code: Option<i64>,
    pub title: String,
}

#[derive(Debug, Deserialize)]
pub struct TemplateStatusValue {
    pub event: String,
    pub message_template_id: serde_json::Value,
    pub message_template_name: Option<String>,
    pub reason: Option<String>,
}

const OPT_OUT_WORDS: [&str; 3] = ["STOP", "UNSUBSCRIBE", "STOP ALL"];
const OPT_IN_WORD: &str = "START";

/// Records what Meta reported about one company's account.
///
/// Each company signs with its own app secret, so a valid signature doesn't prove the payload is about its own number.
/// Anything about another account is ignored.
pub async fn record(account: &WhatsAppAccount, notification: Notification) -> laravel::Result<()> {
    let changes = notification
        .entry
        .into_iter()
        .filter(|entry| entry.id == account.business_account_id)
        .flat_map(|entry| entry.changes);

    for change in changes {
        match change {
            Change::Messages(value) if value.metadata.phone_number_id == account.phone_number_id => {
                for status in &value.statuses {
                    record_status(account.company_id, status).await?;
                }

                for incoming in &value.messages {
                    record_incoming(account.company_id, incoming, &value.contacts).await?;
                }
            }
            Change::MessageTemplateStatusUpdate(value) => record_template_status(account.company_id, value).await?,
            Change::Messages(_) | Change::Other => {}
        }
    }

    Ok(())
}

async fn record_status(company_id: i64, status: &Status) -> laravel::Result<()> {
    let next = match status.status.as_str() {
        "sent" => MessageStatus::Sent,
        "delivered" => MessageStatus::Delivered,
        "read" => MessageStatus::Read,
        "failed" => MessageStatus::Failed,
        _ => return Ok(()),
    };

    db::transaction(async |_| {
        let Some(mut message) = Message::query()
            .filter(Message::company_id.eq(company_id) & Message::wa_message_id.eq(&status.id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(());
        };

        // Meta doesn't guarantee order, so a late "delivered" must not overwrite "read". It also repeats itself...
        if message.status == next || next != MessageStatus::Failed && rank(next) <= rank(message.status) {
            return Ok(());
        }

        if next == MessageStatus::Failed {
            let error = status.errors.first();
            let reason = error.map(|error| error.title.clone());

            return campaign_results::record_failure(&mut message, reason, error.and_then(|error| error.code)).await;
        }

        campaign_results::record_progress(&mut message, next).await
    })
    .await
}

async fn record_incoming(company_id: i64, incoming: &Incoming, profiles: &[Profile]) -> laravel::Result<()> {
    if Message::query()
        .filter(Message::company_id.eq(company_id))
        .filter(Message::wa_message_id.eq(&incoming.id))
        .exists()
        .await?
    {
        return Ok(());
    }

    let phone = Contact::normalize_phone(&incoming.from);
    let name = profiles
        .iter()
        .find(|profile| profile.wa_id == incoming.from)
        .and_then(|profile| profile.profile.as_ref())
        .map_or_else(|| phone.clone(), |profile| profile.name.clone());

    let contact = Contact::first_or_create(
        Contact::company_id.eq(company_id) & Contact::phone.eq(&phone),
        create!(Contact { name, saved: false, .. }),
    )
    .found_or_created()
    .await?;
    if let FoundOrCreated::Created(contact) = &contact {
        outgoing_webhooks::contact_created(contact).await?;
    }
    let mut contact = contact.into_model();

    let body = incoming
        .text
        .as_ref()
        .or(incoming.button.as_ref())
        .map_or_else(|| format!("[{}]", incoming.kind), |text| text.body.clone());

    create!(Message {
        company_id: company_id,
        contact: &contact,
        direction: Direction::Inbound,
        body: &body,
        status: MessageStatus::Received,
        wa_message_id: &incoming.id,
    })
    .await?;

    Conversation::record_inbound(&contact).await?;

    let command = body.trim().to_uppercase();
    if OPT_OUT_WORDS.contains(&command.as_str()) {
        set_subscribed(&mut contact, false).await?;
        return Ok(());
    }

    if command == OPT_IN_WORD {
        set_subscribed(&mut contact, true).await?;
    }

    if Company::find_or_fail(company_id).await?.is_suspended() {
        return Ok(());
    }

    let auto_replies = AutoReply::query()
        .filter(AutoReply::company_id.eq(company_id))
        .filter(AutoReply::is_active())
        .order_by(AutoReply::id)
        .get()
        .await?;

    if let Some(auto_reply) = auto_replies.iter().find(|auto_reply| auto_reply.matches(&body)) {
        inbox::send_text(&contact, &auto_reply.reply, None).await?;
    }

    Ok(())
}

async fn set_subscribed(contact: &mut Contact, subscribed: bool) -> laravel::Result<()> {
    outgoing_webhooks::contact_changes(contact.company_id, &[contact.id], async {
        update!(contact { subscribed }).await
    })
    .await?;

    Ok(())
}

async fn record_template_status(company_id: i64, value: TemplateStatusValue) -> laravel::Result<()> {
    let meta_id = match &value.message_template_id {
        serde_json::Value::String(id) => id.clone(),
        id => id.to_string(),
    };

    let mut lookup = MessageTemplate::meta_template_id.eq(&meta_id);
    if let Some(name) = &value.message_template_name {
        lookup |= MessageTemplate::name.eq(name);
    }

    let Some(mut template) = MessageTemplate::first_where(MessageTemplate::company_id.eq(company_id) & lookup).await?
    else {
        return Ok(());
    };

    match value.event.as_str() {
        "APPROVED" => {
            update!(template {
                status: TemplateStatus::Approved,
                rejection_reason: None::<String>
            })
            .await?
        }
        "REJECTED" => {
            update!(template {
                status: TemplateStatus::Rejected,
                rejection_reason: value.reason
            })
            .await?
        }
        "PENDING" => {
            update!(template {
                status: TemplateStatus::Pending
            })
            .await?
        }
        _ => {}
    }

    Ok(())
}

fn rank(status: MessageStatus) -> u8 {
    match status {
        MessageStatus::Queued => 0,
        MessageStatus::Sent => 1,
        MessageStatus::Delivered => 2,
        MessageStatus::Read => 3,
        MessageStatus::Failed | MessageStatus::Received => 4,
    }
}

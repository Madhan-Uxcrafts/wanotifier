use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use serde::Deserialize;

use crate::actions::automations::{self, Command};
use crate::actions::identities::Identity;
use crate::actions::inbox::MissingDetail;
use crate::actions::reports::prices::calling_code;
use crate::actions::sending_limits::LimitReached;
use crate::actions::{campaign_results, chatbots, identities, inbox, sequences, templates};
use crate::jobs::DownloadMedia;
use crate::models::{
    AutoReply, AutoReplyRun, Company, Contact, ContactCard, Direction, MediaKind, Message, MessageStatus,
    MessageTemplate, ReceivedContent, TemplateStatus, TemplateValues, WhatsAppAccount,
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
    pub wa_id: Option<String>,
    pub user_id: Option<String>,
    pub profile: Option<ProfileName>,
}

#[derive(Debug, Deserialize)]
pub struct ProfileName {
    pub name: Option<String>,
    pub username: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Incoming {
    pub id: String,
    /// Missing when the contact has a username and Meta keeps their number private.
    pub from: Option<String>,
    pub from_user_id: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub text: Option<Text>,
    pub button: Option<Text>,
    pub interactive: Option<Interactive>,
    pub image: Option<IncomingMedia>,
    pub video: Option<IncomingMedia>,
    pub audio: Option<IncomingMedia>,
    pub document: Option<IncomingMedia>,
    pub sticker: Option<IncomingMedia>,
    pub location: Option<IncomingLocation>,
    #[serde(default)]
    pub contacts: Vec<IncomingContact>,
    pub system: Option<IdentityChange>,
}

/// Someone changed their number, which also gives them another user ID.
#[derive(Debug, Deserialize)]
pub struct IdentityChange {
    pub wa_id: Option<String>,
    pub user_id: Option<String>,
    pub previous_user_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Interactive {
    pub button_reply: Option<Choice>,
    pub list_reply: Option<Choice>,
}

#[derive(Debug, Deserialize)]
pub struct Choice {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Deserialize)]
pub struct IncomingMedia {
    pub id: String,
    #[serde(default)]
    pub mime_type: String,
    pub caption: Option<String>,
    pub filename: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IncomingLocation {
    pub latitude: f64,
    pub longitude: f64,
    pub name: Option<String>,
    pub address: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IncomingContact {
    #[serde(default)]
    pub name: IncomingContactName,
    pub org: Option<IncomingOrganization>,
    #[serde(default)]
    pub phones: Vec<IncomingPhone>,
    #[serde(default)]
    pub emails: Vec<IncomingEmail>,
}

#[derive(Debug, Default, Deserialize)]
pub struct IncomingContactName {
    pub formatted_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IncomingOrganization {
    pub company: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IncomingPhone {
    pub phone: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IncomingEmail {
    pub email: Option<String>,
}

impl Incoming {
    fn sender(&self) -> Option<Identity> {
        Identity::new(self.from.as_deref(), self.from_user_id.as_deref())
    }

    /// What they sent besides plain text, if it's something the inbox can show.
    fn received(&self) -> Option<ReceivedContent> {
        let media = [
            (MediaKind::Image, &self.image),
            (MediaKind::Video, &self.video),
            (MediaKind::Audio, &self.audio),
            (MediaKind::Document, &self.document),
            (MediaKind::Sticker, &self.sticker),
        ];
        if let Some((kind, media)) = media
            .into_iter()
            .find_map(|(kind, media)| Some((kind, media.as_ref()?)))
        {
            return Some(ReceivedContent::Media {
                kind,
                wa_media_id: media.id.clone(),
                mime_type: media.mime_type.clone(),
                name: media.filename.clone(),
                caption: media.caption.clone(),
                media_id: None,
                failed: false,
            });
        }

        if let Some(interactive) = &self.interactive {
            let choice = interactive.button_reply.as_ref().or(interactive.list_reply.as_ref())?;

            return Some(ReceivedContent::Choice {
                id: choice.id.clone(),
                title: choice.title.clone(),
            });
        }

        if let Some(location) = &self.location {
            return Some(ReceivedContent::Location {
                latitude: location.latitude,
                longitude: location.longitude,
                name: location.name.clone(),
                address: location.address.clone(),
            });
        }

        (!self.contacts.is_empty()).then(|| ReceivedContent::Contacts {
            contacts: self.contacts.iter().map(IncomingContact::card).collect(),
        })
    }
}

impl IncomingContact {
    fn card(&self) -> ContactCard {
        let phones: Vec<String> = self.phones.iter().filter_map(|phone| phone.phone.clone()).collect();
        let name = self.name.formatted_name.clone().or_else(|| phones.first().cloned());

        ContactCard {
            name: name.unwrap_or_else(|| "Unnamed".to_owned()),
            organization: self.org.as_ref().and_then(|org| org.company.clone()),
            phones,
            emails: self.emails.iter().filter_map(|email| email.email.clone()).collect(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Text {
    #[serde(alias = "text")]
    pub body: String,
}

#[derive(Debug, Deserialize)]
pub struct Status {
    pub id: String,
    pub recipient_user_id: Option<String>,
    pub status: String,
    /// When it happened, in Unix seconds.
    pub timestamp: Option<String>,
    pub pricing: Option<Pricing>,
    #[serde(default)]
    pub errors: Vec<StatusError>,
}

impl Status {
    fn happened_at(&self) -> Timestamp {
        self.timestamp
            .as_ref()
            .and_then(|seconds| seconds.parse().ok())
            .and_then(|seconds| Timestamp::from_second(seconds).ok())
            .unwrap_or_else(|| laravel::now().timestamp())
    }
}

/// How Meta charges for a message. It comes with the delivered or the read update, and never says how much.
#[derive(Debug, Deserialize)]
pub struct Pricing {
    pub billable: Option<bool>,
    pub pricing_model: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub category: Option<String>,
}

impl Pricing {
    /// Meta is replacing `billable` with `type`, where everything but `regular` is free.
    fn is_billable(&self) -> Option<bool> {
        self.kind.as_ref().map(|kind| kind == "regular").or(self.billable)
    }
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
                // Boxed, because together these are too large for the stack of a debug build...
                for status in &value.statuses {
                    if let Some(user_id) = &status.recipient_user_id {
                        Box::pin(identities::learn(account.company_id, &status.id, user_id)).await?;
                    }
                    Box::pin(record_status(account.company_id, status)).await?;
                }

                for incoming in &value.messages {
                    if let Some(change) = &incoming.system {
                        Box::pin(record_identity_change(account.company_id, incoming, change)).await?;
                        continue;
                    }
                    let Some(sender) = incoming.sender() else {
                        continue;
                    };

                    // One transaction, so that a message is never saved without the chatbot that answers it...
                    Box::pin(db::transaction_with_attempts(3, async |_| {
                        chatbots::hold_conversations(account.company_id, sender.matches()).await?;
                        Box::pin(record_incoming(account.company_id, incoming, &sender, &value.contacts)).await
                    }))
                    .await?;
                }
            }
            Change::MessageTemplateStatusUpdate(value) => record_template_status(account.company_id, value).await?,
            Change::Messages(_) | Change::Other => {}
        }
    }

    Ok(())
}

async fn record_identity_change(company_id: i64, incoming: &Incoming, change: &IdentityChange) -> laravel::Result<()> {
    let previous_user_id = change.previous_user_id.as_deref().or(incoming.from_user_id.as_deref());
    let (Some(old), Some(new)) = (
        Identity::new(incoming.from.as_deref(), previous_user_id),
        Identity::new(change.wa_id.as_deref(), change.user_id.as_deref()),
    ) else {
        return Ok(());
    };

    db::transaction_with_attempts(3, async |_| {
        chatbots::hold_conversations(company_id, old.matches() | new.matches()).await?;
        identities::change(company_id, &old, &new).await
    })
    .await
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

        Box::pin(save_details(&mut message, next, status)).await?;

        // Meta doesn't guarantee order, so a late "delivered" must not overwrite "read". It also repeats itself...
        if message.status == next || next != MessageStatus::Failed && rank(next) <= rank(message.status) {
            return Ok(());
        }

        if next == MessageStatus::Failed {
            let error = status.errors.first();
            let reason = error.map(|error| error.title.clone());

            let code = error.and_then(|error| error.code);

            return Box::pin(campaign_results::record_failure(&mut message, reason, code)).await;
        }

        Box::pin(campaign_results::record_progress(&mut message, next)).await
    })
    .await
}

/// Saves when the update happened and how Meta charges for the message, which matters even when the update is late.
async fn save_details(message: &mut Message, next: MessageStatus, status: &Status) -> laravel::Result<()> {
    let happened_at = Some(status.happened_at());
    let at = |is_next: bool, saved: Option<Timestamp>| saved.or(happened_at.filter(|_| is_next));

    update!(message {
        sent_at: at(next == MessageStatus::Sent, message.sent_at),
        delivered_at: at(next == MessageStatus::Delivered, message.delivered_at),
        read_at: at(next == MessageStatus::Read, message.read_at),
    })
    .await?;

    let Some(pricing) = status.pricing.as_ref().filter(|_| message.pricing_category.is_none()) else {
        return Ok(());
    };
    let contact = Contact::find_or_fail(message.contact_id).await?;

    update!(message {
        calling_code: contact.phone.as_deref().and_then(calling_code),
        billable: pricing.is_billable(),
        pricing_category: pricing.category.as_ref().map(|category| category.replace('-', "_")),
        pricing_type: pricing.kind.clone(),
        pricing_model: pricing.pricing_model.clone(),
    })
    .await?;

    Ok(())
}

async fn record_incoming(
    company_id: i64,
    incoming: &Incoming,
    sender: &Identity,
    profiles: &[Profile],
) -> laravel::Result<()> {
    if Message::query()
        .filter(Message::company_id.eq(company_id))
        .filter(Message::wa_message_id.eq(&incoming.id))
        .exists()
        .await?
    {
        return Ok(());
    }

    let profile = profiles
        .iter()
        .find(|profile| {
            let has_id = |id: &Option<String>, sender: &Option<String>| id.is_some() && id == sender;

            has_id(&profile.wa_id, &incoming.from) || has_id(&profile.user_id, &incoming.from_user_id)
        })
        .and_then(|profile| profile.profile.as_ref());
    let name = profile.and_then(|profile| profile.name.as_deref());
    let username = profile.and_then(|profile| profile.username.as_deref());
    let mut contact = Box::pin(identities::recognize(company_id, sender, name, username)).await?;

    let received = incoming.received();
    let text = incoming.text.as_ref().or(incoming.button.as_ref());
    let body = match (text, &received) {
        (Some(text), _) => text.body.clone(),
        (None, Some(received)) => received.summary(),
        (None, None) => format!("[{}]", incoming.kind),
    };
    // Only what they wrote or chose can be a command or a keyword, never our own description of a file...
    let words = match (text, &received) {
        (Some(text), _) => Some(text.body.clone()),
        (None, received) => received
            .as_ref()
            .and_then(|received| received.words().map(str::to_owned)),
    };

    let message = create!(Message {
        company_id: company_id,
        contact: &contact,
        direction: Direction::Inbound,
        body: &body,
        received: received,
        status: MessageStatus::Received,
        wa_message_id: &incoming.id,
    })
    .await?;

    inbox::receive(&contact).await?;
    Box::pin(sequences::contact_replied(&contact)).await?;

    if matches!(message.received, Some(ReceivedContent::Media { .. })) {
        DownloadMedia {
            message: message.clone(),
        }
        .dispatch()
        .await?;
    }

    let mut answered = match automations::follow_command(&mut contact, &message, words.as_deref()).await? {
        Command::OptOut => {
            chatbots::opted_out(&contact).await?;
            return Ok(());
        }
        Command::OptIn { confirmed } => confirmed,
        Command::None => false,
    };

    if Company::find_or_fail(company_id).await?.is_suspended() {
        return Ok(());
    }

    let answered_by_bot = Box::pin(chatbots::receive(&contact, &message, words.as_deref())).await?;
    answered |= answered_by_bot;

    if let Some(words) = words.as_ref().filter(|_| contact.subscribed && !answered_by_bot) {
        let auto_replies = AutoReply::query()
            .filter(AutoReply::company_id.eq(company_id))
            .filter(AutoReply::is_active())
            .order_by(AutoReply::id)
            .get()
            .await?;

        if let Some(auto_reply) = auto_replies.iter().find(|auto_reply| auto_reply.matches(words)) {
            answered |= run_auto_reply(auto_reply, &contact).await?;
        }
    }

    if !answered {
        automations::answer(&contact, &message).await?;
    }

    Ok(())
}

/// Answers the contact and logs it. An answer that can't be sent, such as a deleted template, is logged as well.
/// Returns whether it answered.
async fn run_auto_reply(auto_reply: &AutoReply, contact: &Contact) -> laravel::Result<bool> {
    let (message_id, error) = match answer(auto_reply, contact).await? {
        Ok(message) => (Some(message.id), None),
        Err(reason) => (None, Some(reason)),
    };

    create!(AutoReplyRun {
        company_id: auto_reply.company_id,
        auto_reply: auto_reply,
        contact: contact,
        message_id: message_id,
        error: error,
    })
    .await?;

    Ok(message_id.is_some())
}

async fn answer(auto_reply: &AutoReply, contact: &Contact) -> laravel::Result<Result<Message, String>> {
    if let Some(content) = &auto_reply.content {
        return Ok(Ok(inbox::send_content(contact, content.clone(), None).await?));
    }

    let template = match auto_reply.message_template_id {
        Some(id) => MessageTemplate::find(id).await?,
        None => None,
    };
    let Some(template) = template else {
        return Ok(Err("The template of this auto-reply was deleted.".to_owned()));
    };
    if template.status != TemplateStatus::Approved {
        return Ok(Err("The template of this auto-reply isn't approved by Meta.".to_owned()));
    }

    let values: TemplateValues = auto_reply.template_values.clone().unwrap_or_default();
    if templates::check_values(&template, &values).await.is_err() {
        return Ok(Err("The template has changed and needs other values.".to_owned()));
    }

    match Box::pin(inbox::send_template(contact, &template, values, None)).await {
        Ok(message) => Ok(Ok(message)),
        Err(error) if error.is::<LimitReached>() || error.is::<MissingDetail>() => Ok(Err(error.to_string())),
        Err(error) => Err(error),
    }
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

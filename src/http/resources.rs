use std::collections::BTreeMap;

use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{Contact, Direction, MediaKind, Message, MessageContent, MessageStatus, ReceivedContent};

/// A contact as the API and webhooks show it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ContactResource {
    pub id: i64,
    /// `None` when WhatsApp keeps the number of someone with a username private.
    pub phone: Option<String>,
    pub whatsapp_user_id: Option<String>,
    pub username: Option<String>,
    pub name: String,
    pub first_name: String,
    pub last_name: Option<String>,
    pub email: Option<String>,
    pub status: &'static str,
    pub lists: Vec<NamedResource>,
    pub tags: Vec<NamedResource>,
    pub attributes: BTreeMap<String, String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A list or a tag.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NamedResource {
    pub id: i64,
    pub name: String,
}

/// A message as the API and webhooks show it.
#[derive(Clone, Debug, Serialize)]
pub struct MessageResource {
    pub id: i64,
    pub contact_id: i64,
    pub direction: Direction,
    pub r#type: &'static str,
    pub text: String,
    pub status: MessageStatus,
    pub error: Option<String>,
    pub whatsapp_id: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl ContactResource {
    pub async fn find(id: i64) -> laravel::Result<ContactResource> {
        let contact = Contact::query()
            .with((Contact::contact_lists, Contact::tags, Contact::custom_attributes))
            .find_or_fail(id)
            .await?;

        Ok(contact.into())
    }

    pub async fn find_many(ids: &[i64]) -> laravel::Result<Vec<ContactResource>> {
        let mut resources = Vec::with_capacity(ids.len());

        // SQLite caps the number of bound values in one statement...
        for ids in ids.chunks(500) {
            let contacts = Contact::query()
                .with((Contact::contact_lists, Contact::tags, Contact::custom_attributes))
                .filter(Contact::id.is_in(ids))
                .order_by(Contact::id)
                .get()
                .await?;
            resources.extend(contacts.into_iter().map(ContactResource::from));
        }

        Ok(resources)
    }

    pub fn is_subscribed(&self) -> bool {
        self.status == "subscribed"
    }

    /// Whether anything besides the time of the last change is different.
    pub fn differs_from(&self, other: &ContactResource) -> bool {
        let other = ContactResource {
            updated_at: self.updated_at,
            ..other.clone()
        };

        *self != other
    }
}

/// Needs the contact's lists, tags and custom attributes to be loaded.
impl From<Contact> for ContactResource {
    fn from(contact: Contact) -> Self {
        let mut lists: Vec<NamedResource> = contact
            .contact_lists
            .iter()
            .map(|list| NamedResource {
                id: list.id,
                name: list.name.clone(),
            })
            .collect();
        let mut tags: Vec<NamedResource> = contact
            .tags
            .iter()
            .map(|tag| NamedResource {
                id: tag.id,
                name: tag.name.clone(),
            })
            .collect();
        lists.sort_by_key(|list| list.id);
        tags.sort_by_key(|tag| tag.id);

        ContactResource {
            id: contact.id,
            first_name: contact.first_name().to_owned(),
            status: if contact.subscribed {
                "subscribed"
            } else {
                "unsubscribed"
            },
            lists,
            tags,
            attributes: contact
                .custom_attributes
                .iter()
                .map(|attribute| (attribute.name.clone(), attribute.value.clone()))
                .collect(),
            phone: contact.phone,
            whatsapp_user_id: contact.wa_user_id,
            username: contact.username,
            name: contact.name,
            last_name: contact.last_name,
            email: contact.email,
            created_at: contact.created_at,
            updated_at: contact.updated_at,
        }
    }
}

impl From<&Message> for MessageResource {
    fn from(message: &Message) -> Self {
        MessageResource {
            id: message.id,
            contact_id: message.contact_id,
            direction: message.direction,
            r#type: message_type(message),
            text: message.body.clone(),
            status: message.status,
            error: message.error.clone(),
            whatsapp_id: message.wa_message_id.clone(),
            created_at: message.created_at,
            updated_at: message.updated_at,
        }
    }
}

fn message_type(message: &Message) -> &'static str {
    if message.message_template_id.is_some() {
        return "template";
    }

    match (&message.content, &message.received) {
        (Some(content), _) => match content {
            MessageContent::Text { .. } => "text",
            MessageContent::Image { .. } => "image",
            MessageContent::Video { .. } => "video",
            MessageContent::Audio { .. } => "audio",
            MessageContent::Document { .. } => "document",
            MessageContent::Buttons { .. } => "buttons",
            MessageContent::List { .. } => "list",
            MessageContent::UrlButton { .. } => "url_button",
            MessageContent::LocationRequest { .. } => "location_request",
        },
        (None, Some(received)) => match received {
            ReceivedContent::Media { kind, .. } => match kind {
                MediaKind::Image => "image",
                MediaKind::Video => "video",
                MediaKind::Audio => "audio",
                MediaKind::Document => "document",
                MediaKind::Sticker => "sticker",
            },
            ReceivedContent::Location { .. } => "location",
            ReceivedContent::Contacts { .. } => "contacts",
            ReceivedContent::Choice { .. } => "choice",
        },
        (None, None) => "text",
    }
}

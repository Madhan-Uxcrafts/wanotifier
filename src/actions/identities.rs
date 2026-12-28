//! Who someone is on WhatsApp. People with a username can keep their number to themselves, and are then only known by
//! the user ID that Meta gave them. That ID belongs to one number, so it changes when they get another one.

use laravel::db::{self, Condition, col};
use laravel::model::{FoundOrCreated, create, update};

use crate::actions::{chatbots, contacts, outgoing_webhooks, sequences};
use crate::models::{
    AutoReplyRun, AutomationRun, Contact, ContactAttribute, Conversation, ConversationAssignment, ConversationStatus,
    EnrollmentStatus, Message, SequenceEnrollment, StopReason, Trigger,
};

/// A phone number, a user ID, or both.
#[derive(Clone, Debug)]
pub struct Identity {
    phone: Option<String>,
    user_id: Option<String>,
}

impl Identity {
    /// Returns `None` when there is neither a number nor a user ID.
    pub fn new(phone: Option<&str>, user_id: Option<&str>) -> Option<Self> {
        let phone = phone.map(Contact::normalize_phone).filter(|phone| !phone.is_empty());
        let user_id = user_id.filter(|id| !id.is_empty()).map(str::to_owned);

        (phone.is_some() || user_id.is_some()).then_some(Identity { phone, user_id })
    }

    /// Every contact with this number or this user ID, which can be two until they are merged.
    pub fn matches(&self) -> Condition {
        let phone = self.phone.as_ref().map(|phone| Contact::phone.eq(phone));
        let user_id = self.user_id.as_ref().map(|id| Contact::wa_user_id.eq(id));

        db::any(phone.into_iter().chain(user_id))
    }

    async fn contacts(&self, company_id: i64) -> laravel::Result<Vec<Contact>> {
        Contact::query()
            .filter(Contact::company_id.eq(company_id) & self.matches())
            .order_by(Contact::id)
            .get()
            .await
    }

    fn has_user_id_of(&self, contact: &Contact) -> bool {
        self.user_id.is_some() && self.user_id == contact.wa_user_id
    }

    fn has_phone_of(&self, contact: &Contact) -> bool {
        self.phone.is_some() && self.phone == contact.phone
    }
}

/// Finds or adds the contact who wrote, and remembers what is new about them. Call it in a transaction, after
/// `chatbots::hold_conversations`.
pub async fn recognize(
    company_id: i64,
    identity: &Identity,
    name: Option<&str>,
    username: Option<&str>,
) -> laravel::Result<Contact> {
    let mut found = identity.contacts(company_id).await?;
    // The one with the number stays, as it is the one that the team or another system added...
    found.sort_by_key(|contact| !identity.has_phone_of(contact));

    let mut found = found.into_iter();
    let Some(mut contact) = found.next() else {
        return add(company_id, identity, name, username).await;
    };
    for other in found {
        contact = merge(other, contact).await?;
    }

    let username = username.map(str::to_owned).or_else(|| contact.username.clone());
    let user_id = identity.user_id.clone().or_else(|| contact.wa_user_id.clone());
    if username != contact.username || user_id != contact.wa_user_id {
        update!(contact {
            username,
            wa_user_id: user_id
        })
        .await?;
    }
    if identity.phone.is_some() && !identity.has_phone_of(&contact) {
        contact = outgoing_webhooks::contact_changes(company_id, &[contact.id], async {
            let mut contact = contact.clone();
            update!(contact { phone: &identity.phone }).await?;

            Ok(contact)
        })
        .await?;
    }

    Ok(contact)
}

async fn add(
    company_id: i64,
    identity: &Identity,
    name: Option<&str>,
    username: Option<&str>,
) -> laravel::Result<Contact> {
    let name = name
        .or(username)
        .or(identity.phone.as_deref())
        .unwrap_or("WhatsApp user");
    let key = match &identity.phone {
        Some(phone) => Contact::phone.eq(phone),
        None => Contact::wa_user_id.eq(&identity.user_id),
    };
    let contact = Contact::first_or_create(
        Contact::company_id.eq(company_id) & key,
        create!(Contact {
            name: name,
            phone: &identity.phone,
            wa_user_id: &identity.user_id,
            username: username,
            saved: false,
            ..
        }),
    )
    .found_or_created()
    .await?;
    if let FoundOrCreated::Created(contact) = &contact {
        outgoing_webhooks::contact_created(contact).await?;
    }

    Ok(contact.into_model())
}

/// Remembers the user ID of the person who got a message, so that they are recognized when they write without a number.
pub async fn learn(company_id: i64, wa_message_id: &str, user_id: &str) -> laravel::Result<()> {
    let recipient = Contact::query()
        .filter(Contact::company_id.eq(company_id))
        .has_where(Contact::messages, Message::wa_message_id.eq(wa_message_id));
    let Some(contact) = recipient.clone().first().await? else {
        return Ok(());
    };
    let Some(identity) = Identity::new(None, Some(user_id)).filter(|identity| !identity.has_user_id_of(&contact))
    else {
        return Ok(());
    };

    db::transaction_with_attempts(3, async |_| {
        chatbots::hold_conversations(company_id, Contact::id.eq(contact.id) | identity.matches()).await?;
        let Some(mut contact) = recipient.clone().first().await? else {
            return Ok(());
        };
        for other in identity.contacts(company_id).await? {
            if other.id != contact.id {
                contact = merge(other, contact).await?;
            }
        }
        update!(contact { wa_user_id: user_id }).await?;

        Ok(())
    })
    .await
}

/// Follows someone to their new number, which Meta may keep to itself. Their old number is no longer theirs then.
/// Call it in a transaction, after `chatbots::hold_conversations`.
pub async fn change(company_id: i64, old: &Identity, new: &Identity) -> laravel::Result<()> {
    let mut found = old.contacts(company_id).await?;
    found.sort_by_key(|contact| !old.has_user_id_of(contact));
    let Some(mut contact) = found.into_iter().next() else {
        return Ok(());
    };

    for other in new.contacts(company_id).await? {
        if other.id != contact.id {
            contact = merge(other, contact).await?;
        }
    }

    outgoing_webhooks::contact_changes(company_id, &[contact.id], async {
        let mut contact = contact.clone();
        update!(contact {
            phone: &new.phone,
            wa_user_id: &new.user_id
        })
        .await?;

        Ok(())
    })
    .await
}

/// Moves everything of `from` to `into` and deletes `from`, because they turned out to be the same person. Whoever
/// unsubscribed as one of them stays unsubscribed.
async fn merge(from: Contact, into: Contact) -> laravel::Result<Contact> {
    let merged = outgoing_webhooks::contact_changes(into.company_id, &[into.id], async {
        let (from, mut into) = (from.clone(), into.clone());

        update!(Message::query().filter(Message::contact_id.eq(from.id)) { contact_id: into.id }).await?;
        update!(AutoReplyRun::query().filter(AutoReplyRun::contact_id.eq(from.id)) { contact_id: into.id }).await?;
        update!(AutomationRun::query().filter(AutomationRun::contact_id.eq(from.id)) { contact_id: into.id }).await?;
        update!(Trigger::query().filter(Trigger::contact_id.eq(from.id)) { contact_id: into.id }).await?;
        chatbots::move_sessions(&from, &into).await?;
        sequences::move_enrollments(&from, &into).await?;
        merge_conversations(&from, &into).await?;
        copy_details(&from, &into).await?;

        update!(into {
            email: into.email.clone().or_else(|| from.email.clone()),
            subscribed: into.subscribed && from.subscribed,
            saved: into.saved || from.saved,
            username: into.username.clone().or_else(|| from.username.clone()),
            picture_path: into.picture_path.clone().or_else(|| from.picture_path.clone()),
        })
        .await?;
        from.delete().await?;

        Ok(into)
    })
    .await?;

    if !merged.subscribed {
        chatbots::opted_out(&merged).await?;
        let active = SequenceEnrollment::query()
            .filter(SequenceEnrollment::contact_id.eq(merged.id))
            .filter(SequenceEnrollment::status.eq(EnrollmentStatus::Active));
        sequences::stop(active, StopReason::Unsubscribed).await?;
    }

    Ok(merged)
}

async fn merge_conversations(from: &Contact, into: &Contact) -> laravel::Result<()> {
    let Some(mut old) = Conversation::first_where(Conversation::contact_id.eq(from.id)).await? else {
        return Ok(());
    };
    let Some(mut kept) = Conversation::first_where(Conversation::contact_id.eq(into.id)).await? else {
        update!(old { contact_id: into.id }).await?;
        return Ok(());
    };

    let is_open = [&old, &kept]
        .iter()
        .any(|conversation| conversation.status == ConversationStatus::Open);
    let takes_over = !kept.is_assigned();
    update!(kept {
        status: if is_open {
            ConversationStatus::Open
        } else {
            ConversationStatus::Closed
        },
        unread: kept.unread || old.unread,
        last_message_at: kept.last_message_at.max(old.last_message_at),
        last_inbound_at: kept.last_inbound_at.max(old.last_inbound_at),
        read_at: kept.read_at.max(old.read_at),
        waiting_since: kept.waiting_since.or(old.waiting_since),
        bots_paused_at: kept.bots_paused_at.or(old.bots_paused_at),
        assigned_user_id: if takes_over {
            old.assigned_user_id
        } else {
            kept.assigned_user_id
        },
        assigned_team_id: if takes_over {
            old.assigned_team_id
        } else {
            kept.assigned_team_id
        },
    })
    .await?;
    update!(ConversationAssignment::query().filter(ConversationAssignment::conversation_id.eq(old.id)) {
        conversation_id: kept.id,
    })
    .await?;
    db::table("first_replies")
        .filter(col("conversation_id").eq(old.id))
        .update(db::values! { conversation_id: kept.id })
        .await?;
    old.delete().await
}

async fn copy_details(from: &Contact, into: &Contact) -> laravel::Result<()> {
    let mut from = from.clone();
    from.load((Contact::tags, Contact::contact_lists, Contact::custom_attributes))
        .await?;

    let tag_ids: Vec<i64> = from.tags.iter().map(|tag| tag.id).collect();
    contacts::add_tags(&[into.id], &tag_ids).await?;
    let list_ids: Vec<i64> = from.contact_lists.iter().map(|list| list.id).collect();
    contacts::add_to_lists(&[into.id], &list_ids).await?;

    for attribute in from.custom_attributes.iter() {
        ContactAttribute::first_or_create(
            ContactAttribute::contact_id.eq(into.id) & ContactAttribute::name.eq(&attribute.name),
            create!(ContactAttribute {
                value: &attribute.value,
                ..
            }),
        )
        .await?;
    }

    Ok(())
}

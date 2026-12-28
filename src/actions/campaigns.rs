use laravel::db::{self, Builder, Json};
use laravel::model::{ModelList, Relation, row, update};
use laravel::prelude::*;
use laravel::time::Span;

use crate::actions::sending_limits::{self, LimitReached};
use crate::config::services::WhatsApp;
use crate::jobs::QueueBroadcast;
use crate::models::{
    Campaign, Company, Contact, ContactList, Direction, Message, MessageStatus, MessageTemplate, SmartSegment, Tag,
    TemplateStatus, User, WhatsAppAccount,
};
use crate::services::whatsapp::WhatsAppError;

/// Workers take these jobs only when nothing is waiting on the default queue, such as a reply to a customer.
pub const BROADCASTS: &str = "broadcasts";

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum CannotLaunch {
    #[error("This broadcast has already been sent.")]
    AlreadyLaunched,
    #[error("This broadcast is no longer due.")]
    NotDue,
    #[error("This company is suspended.")]
    Suspended,
    #[error("The template of this broadcast isn't approved by WhatsApp.")]
    TemplateNotApproved,
    #[error("The template has changed and needs other values. Edit the broadcast and fill them in.")]
    WrongValues,
    #[error("No subscribed contacts match this broadcast's lists, segments and tags.")]
    NoRecipients,
}

/// Whether the error explains why a broadcast can't go out, rather than being a fault in the app.
pub fn is_refusal(error: &laravel::Error) -> bool {
    error.is::<CannotLaunch>() || error.is::<LimitReached>() || error.is::<WhatsAppError>()
}

/// Whom a broadcast reaches: everyone subscribed in any of the lists or segments, narrowed down by tags.
pub struct Audience {
    pub list_ids: Vec<i64>,
    pub segments: Vec<SmartSegment>,
    pub included_tag_ids: Vec<i64>,
    pub excluded_tag_ids: Vec<i64>,
}

impl Audience {
    async fn of(campaign: &Campaign) -> laravel::Result<Audience> {
        Ok(Audience {
            list_ids: campaign.contact_lists().get().await?.keys(),
            segments: campaign.smart_segments().get().await?,
            included_tag_ids: campaign.included_tags().get().await?.keys(),
            excluded_tag_ids: campaign.excluded_tags().get().await?.keys(),
        })
    }

    pub fn contacts(&self, company_id: i64) -> Builder<Contact> {
        let chosen = Contact::contact_lists.exists_where(ContactList::id.is_in(&self.list_ids))
            | db::any(
                self.segments
                    .iter()
                    .map(|segment| SmartSegment::matches(&segment.filters)),
            );

        Contact::query()
            .filter(Contact::company_id.eq(company_id))
            .filter(Contact::is_subscribed())
            .filter(chosen)
            .when(!self.included_tag_ids.is_empty(), |contacts| {
                contacts.has_where(Contact::tags, Tag::id.is_in(&self.included_tag_ids))
            })
            .when(!self.excluded_tag_ids.is_empty(), |contacts| {
                contacts.doesnt_have_where(Contact::tags, Tag::id.is_in(&self.excluded_tag_ids))
            })
    }
}

/// How long it takes to send this many broadcast messages.
pub fn sending_time(messages: i64) -> Span {
    let rate = laravel::config().section::<WhatsApp>().broadcasts_per_second.max(1);

    (messages * 1000 / i64::from(rate)).milliseconds()
}

/// Launches the scheduled broadcasts whose time has come, or saves why one can't go out.
/// Safe to run at the same time in several processes, as `launch` lets only one of them have each broadcast.
pub async fn launch_due() -> laravel::Result<()> {
    let campaigns = Campaign::query()
        .filter(Campaign::due())
        .order_by(Campaign::scheduled_at)
        .order_by(Campaign::id)
        .get()
        .await?;

    for campaign in campaigns {
        match launch(&campaign, None).await {
            Err(error)
                if matches!(
                    error.downcast_ref::<CannotLaunch>(),
                    Some(CannotLaunch::AlreadyLaunched | CannotLaunch::NotDue)
                ) => {}
            Err(error) if is_refusal(&error) => {
                update!(Campaign::query()
                    .filter(Campaign::due())
                    .filter(Campaign::id.eq(campaign.id) & Campaign::scheduled_at.eq(campaign.scheduled_at))
                {
                    launch_error: error.to_string()
                })
                .await?;
            }
            // Anything else may work a minute from now, and must not hold up the other companies...
            Err(error) => laravel::report(error),
            Ok(_) => {}
        }
    }

    Ok(())
}

/// Queues one message for every contact the campaign reaches, and returns how many were queued. `user` is whoever
/// sends it now, or `None` for a scheduled broadcast, which must still be due.
/// Fails with an error that `is_refusal` recognizes, sending nothing, when the messages could not be delivered or
/// don't all fit in the company's sending limit.
pub async fn launch(campaign: &Campaign, user: Option<&User>) -> laravel::Result<usize> {
    db::transaction(async |_| {
        // Waits for anyone who is changing or launching the same broadcast, and then sees what they did...
        let mut campaign = Campaign::query()
            .filter(Campaign::id.eq(campaign.id))
            .lock_for_update()
            .first_or_fail()
            .await?;
        if campaign.is_launched() {
            return Err(CannotLaunch::AlreadyLaunched.into());
        }
        if user.is_none() && !campaign.is_due() {
            return Err(CannotLaunch::NotDue.into());
        }

        let template = sendable_template(&campaign).await?;
        let contact_ids = Audience::of(&campaign)
            .await?
            .contacts(campaign.company_id)
            .order_by(Contact::id)
            .pluck(Contact::id)
            .await?;
        if contact_ids.is_empty() {
            return Err(CannotLaunch::NoRecipients.into());
        }

        let total = i64::try_from(contact_ids.len())?;
        let company = sending_limits::reserve(campaign.company_id, total).await?;
        update!(campaign {
            user_id: user.map(|user| user.id).or(campaign.user_id),
            launched_at: laravel::now(),
            launch_error: None::<String>,
        })
        .await?;

        for ids in contact_ids.chunks(500) {
            save_messages(&campaign, &template, ids).await?;
        }
        queue_messages(&campaign, company, total, false).await?;

        Ok(contact_ids.len())
    })
    .await
}

async fn sendable_template(campaign: &Campaign) -> laravel::Result<MessageTemplate> {
    if Company::find_or_fail(campaign.company_id).await?.is_suspended() {
        return Err(CannotLaunch::Suspended.into());
    }

    WhatsAppAccount::of(campaign.company_id).await?;
    let template = MessageTemplate::find_or_fail(campaign.message_template_id).await?;
    if template.status != TemplateStatus::Approved {
        return Err(CannotLaunch::TemplateNotApproved.into());
    }
    if template.variable_count() != campaign.body_params.len()
        || template.button_value_count() != campaign.button_params.len()
    {
        return Err(CannotLaunch::WrongValues.into());
    }

    Ok(template)
}

async fn save_messages(campaign: &Campaign, template: &MessageTemplate, contact_ids: &[i64]) -> laravel::Result<()> {
    let contacts = Contact::query()
        .filter(Contact::id.is_in(contact_ids))
        .with(Contact::custom_attributes)
        .order_by(Contact::id)
        .get()
        .await?;
    let messages = contacts.iter().map(|contact| {
        let params = campaign.params_for(contact);

        row!(Message {
            company_id: campaign.company_id,
            contact: contact,
            campaign: campaign,
            message_template: template,
            body: template.render(&params),
            template_params: Json(params),
            template_header_media_id: campaign.header_media_id.or(template.header_media_id),
            template_button_params: Json(campaign.button_params_for(contact)),
            direction: Direction::Outbound,
            status: MessageStatus::Queued,
        })
    });
    Message::insert(messages).await?;

    Ok(())
}

/// Puts the campaign's saved messages on the queue after the company's earlier broadcasts. Call it in the transaction
/// that saves them, with the locked company.
pub(super) async fn queue_messages(
    campaign: &Campaign,
    mut company: Company,
    total: i64,
    retry: bool,
) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let starts_at = company.broadcasting_until.map_or(now, |until| until.max(now));
    update!(company {
        broadcasting_until: starts_at + sending_time(total)
    })
    .await?;
    update!(Campaign::query().filter(Campaign::id.eq(campaign.id)) { unqueued_since: now }).await?;

    QueueBroadcast {
        campaign: campaign.clone(),
        starts_at,
        retry,
    }
    .dispatch()
    .await?;

    Ok(())
}

/// Queues again what a process saved but never put on the queue, because it stopped in between.
pub async fn queue_forgotten() -> laravel::Result<()> {
    // The job itself may take ten minutes, and is tried again when it fails...
    let forgotten = || Campaign::unqueued_since.lt(laravel::now().timestamp() - 1.hour());

    for campaign in Campaign::query().filter(forgotten()).get().await? {
        let claimed = update!(Campaign::query().filter(Campaign::id.eq(campaign.id) & forgotten()) {
            unqueued_since: laravel::now()
        })
        .await?;
        if claimed == 0 {
            continue;
        }

        QueueBroadcast {
            campaign,
            starts_at: laravel::now().timestamp(),
            retry: true,
        }
        .dispatch()
        .await?;
    }

    Ok(())
}

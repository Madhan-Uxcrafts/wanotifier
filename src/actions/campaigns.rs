use laravel::db::{self, Json};
use laravel::model::{ModelList, Relation, row, update};
use laravel::prelude::*;
use laravel::time::Span;

use crate::actions::sending_limits;
use crate::config::services::WhatsApp;
use crate::jobs::QueueBroadcast;
use crate::models::{
    Campaign, Contact, ContactList, Direction, Message, MessageStatus, MessageTemplate, SmartSegment, TemplateStatus,
    WhatsAppAccount,
};

/// Workers take these jobs only when nothing is waiting on the default queue, such as a reply to a customer.
pub const BROADCASTS: &str = "broadcasts";

#[derive(Debug, thiserror::Error)]
pub enum CannotLaunch {
    #[error("This broadcast has already been sent.")]
    AlreadyLaunched,
    #[error("The template of this broadcast isn't approved by WhatsApp.")]
    TemplateNotApproved,
    #[error("The template has changed and needs other values. Create the broadcast again.")]
    WrongValues,
}

/// How long it takes to send this many broadcast messages.
pub fn sending_time(messages: i64) -> Span {
    let rate = laravel::config().section::<WhatsApp>().broadcasts_per_second.max(1);

    (messages * 1000 / i64::from(rate)).milliseconds()
}

/// Queues one message for every subscribed contact in the campaign's lists and segments, and returns how many were
/// queued. Fails with `CannotLaunch`, `WhatsAppError::NotConnected` or `LimitReached`, sending nothing, when the
/// messages could not be delivered or don't all fit in the company's sending limit.
pub async fn launch(campaign: Campaign) -> laravel::Result<usize> {
    if campaign.is_launched() {
        return Err(CannotLaunch::AlreadyLaunched.into());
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

    let list_ids = campaign.contact_lists().get().await?.keys();
    let segments = campaign.smart_segments().get().await?;
    let recipients = Contact::contact_lists.exists_where(ContactList::id.is_in(list_ids))
        | db::any(segments.iter().map(|segment| SmartSegment::matches(&segment.filters)));

    let contacts = Contact::query()
        .filter(Contact::company_id.eq(campaign.company_id))
        .filter(Contact::is_subscribed())
        .filter(recipients)
        .order_by(Contact::id)
        .get()
        .await?;

    let total = i64::try_from(contacts.len())?;
    db::transaction(async |_| {
        let mut company = sending_limits::reserve(campaign.company_id, total).await?;
        let claimed = update!(Campaign::query()
            .filter(Campaign::id.eq(campaign.id))
            .filter(Campaign::launched_at.is_null())
        {
            launched_at: laravel::now()
        })
        .await?;
        if claimed == 0 {
            return Err(CannotLaunch::AlreadyLaunched.into());
        }

        for contacts in contacts.chunks(500) {
            let messages = contacts.iter().map(|contact| {
                let params = campaign.params_for(contact);

                row!(Message {
                    company_id: campaign.company_id,
                    contact: contact,
                    campaign: &campaign,
                    message_template: &template,
                    body: template.render(&params),
                    template_params: Json(params),
                    template_header_media_id: campaign.header_media_id.or(template.header_media_id),
                    template_button_params: campaign.button_params.clone(),
                    direction: Direction::Outbound,
                    status: MessageStatus::Queued,
                })
            });
            Message::insert(messages).await?;
        }

        let now = laravel::now().timestamp();
        let starts_at = company.broadcasting_until.map_or(now, |until| until.max(now));
        update!(company {
            broadcasting_until: starts_at + sending_time(total)
        })
        .await?;

        QueueBroadcast {
            campaign: campaign.clone(),
            starts_at,
        }
        .dispatch()
        .await?;

        Ok(())
    })
    .await?;

    Ok(contacts.len())
}

use laravel::db::{self, Json};
use laravel::model::{ModelList, Relation, create, update};
use laravel::prelude::*;

use crate::actions::sending_limits;
use crate::config::services::WhatsApp;
use crate::jobs::SendMessage;
use crate::models::{Campaign, Contact, ContactList, Direction, Message, MessageStatus, MessageTemplate, SmartSegment};

/// Workers take these jobs only when nothing is waiting on the default queue, such as a reply to a customer.
pub const BROADCASTS: &str = "broadcasts";

#[derive(Debug, thiserror::Error)]
#[error("This broadcast has already been sent.")]
pub struct AlreadyLaunched;

/// Queues one message for every subscribed contact in the campaign's lists and segments, and returns how many were
/// queued. Fails with `LimitReached`, sending nothing, when they don't all fit in the company's sending limit.
pub async fn launch(campaign: Campaign) -> laravel::Result<usize> {
    let template = MessageTemplate::find_or_fail(campaign.message_template_id).await?;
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

    let rate = i64::from(laravel::config().section::<WhatsApp>().broadcasts_per_second.max(1));
    let total = i64::try_from(contacts.len())?;
    let starts_at = db::transaction(async |_| {
        let mut company = sending_limits::reserve(campaign.company_id, total).await?;
        let claimed = update!(Campaign::query()
            .filter(Campaign::id.eq(campaign.id))
            .filter(Campaign::launched_at.is_null())
        {
            launched_at: laravel::now()
        })
        .await?;
        if claimed == 0 {
            return Err(AlreadyLaunched.into());
        }

        let now = laravel::now().timestamp();
        let starts_at = company.broadcasting_until.map_or(now, |until| until.max(now));
        update!(company {
            broadcasting_until: starts_at + (total * 1000 / rate).milliseconds()
        })
        .await?;

        Ok(starts_at)
    })
    .await?;

    for (index, contact) in (0..).zip(&contacts) {
        let params = campaign.params_for(contact);
        let message = create!(Message {
            company_id: campaign.company_id,
            contact: contact,
            campaign: &campaign,
            message_template: &template,
            template_params: Json(params.clone()),
            direction: Direction::Outbound,
            body: template.render(&params),
            status: MessageStatus::Queued,
        })
        .await?;

        // Spread out, so that one company's large broadcast leaves room for the others...
        SendMessage { message }
            .dispatch()
            .on_queue(BROADCASTS)
            .delay(starts_at + (index * 1000 / rate).milliseconds())
            .await?;
    }

    Ok(contacts.len())
}

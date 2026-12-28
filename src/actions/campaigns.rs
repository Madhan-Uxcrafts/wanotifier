use laravel::db::Json;
use laravel::model::{ModelList, create, update};

use crate::jobs::SendMessage;
use crate::models::{Campaign, Contact, ContactList, Direction, Message, MessageStatus, MessageTemplate};

/// Queues one message for every subscribed contact in the campaign's lists, and returns how many were queued.
pub async fn launch(mut campaign: Campaign) -> laravel::Result<usize> {
    let template = MessageTemplate::find_or_fail(campaign.message_template_id).await?;
    let list_ids = campaign.contact_lists().get().await?.keys();

    let contacts = Contact::query()
        .filter(Contact::company_id.eq(campaign.company_id))
        .filter(Contact::is_subscribed())
        .has_where(Contact::contact_lists, ContactList::id.is_in(list_ids))
        .order_by(Contact::id)
        .get()
        .await?;

    update!(campaign {
        launched_at: laravel::now()
    })
    .await?;

    for contact in &contacts {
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

        SendMessage { message }.dispatch().await?;
    }

    Ok(contacts.len())
}

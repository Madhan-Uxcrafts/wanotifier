use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::{sending_limits, templates};
use crate::models::{
    Campaign, Company, ContactList, Message, MessageStatus, MessageTemplate, SmartSegment, TemplateValues,
};

#[laravel::input(fills = Campaign)]
#[validate(authenticated)]
pub struct CampaignForm {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required, exists(MessageTemplate::id, filter = MessageTemplate::company_id.eq(route::<Company>())))]
    message_template_id: i64,
    #[serde(default)]
    #[validate(max_items(20), each(required, max_length(1024)))]
    body_params: Vec<String>,
    header_media_id: Option<i64>,
    #[serde(default)]
    #[validate(max_items(10), each(max_length(2000)))]
    button_params: Vec<String>,
    #[fill(skip)]
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(ContactList::id, filter = ContactList::company_id.eq(route::<Company>()))))]
    contact_list_ids: Vec<i64>,
    #[fill(skip)]
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(SmartSegment::id, filter = SmartSegment::company_id.eq(route::<Company>()))))]
    smart_segment_ids: Vec<i64>,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let campaigns = company
        .campaigns()
        .with(Campaign::message_template)
        .with_count(Campaign::messages)
        .latest(Campaign::created_at)
        .get()
        .await?;

    Ok(inertia::render("Campaigns/Index", props! { campaigns }))
}

pub async fn create(company: Company) -> laravel::Result<Page> {
    let templates = company
        .message_templates()
        .filter(MessageTemplate::is_approved())
        .order_by(MessageTemplate::name)
        .get()
        .await?;
    let lists = company
        .contact_lists()
        .with_count(ContactList::contacts)
        .order_by(ContactList::name)
        .get()
        .await?;

    let segments = company.smart_segments().order_by(SmartSegment::name).get().await?;

    Ok(inertia::render(
        "Campaigns/Create",
        props! { templates, lists, segments },
    ))
}

pub async fn store(company: Company, Valid(input): Valid<CampaignForm>) -> laravel::Result<Redirect> {
    let template = MessageTemplate::find_or_fail(input.message_template_id).await?;

    if !matches!(template.status, crate::models::TemplateStatus::Approved) {
        invalid!(message_template_id => "Only templates that Meta has approved can be broadcast.");
    }

    if input.body_params.len() != template.variable_count() {
        invalid!(body_params => format!("This template needs {} variable values.", template.variable_count()));
    }

    templates::check_values(
        &template,
        &TemplateValues {
            header_media_id: input.header_media_id,
            body_params: input.body_params.clone(),
            button_params: input.button_params.clone(),
        },
    )
    .await?;

    if input.contact_list_ids.is_empty() && input.smart_segment_ids.is_empty() {
        invalid!(contact_list_ids => "Choose at least one list or smart segment.");
    }

    let campaign = create!(Campaign {
        company: &company,
        ..&input
    })
    .await?;
    campaign.contact_lists().sync(&input.contact_list_ids).await?;
    campaign.smart_segments().sync(&input.smart_segment_ids).await?;

    inertia::flash("success", "Broadcast saved. Review it, then send it.")?;

    Ok(redirect!(show, &company, &campaign))
}

pub async fn show(company: Company, campaign: Campaign) -> laravel::Result<Page> {
    let template = MessageTemplate::find_or_fail(campaign.message_template_id).await?;
    let lists = campaign.contact_lists().get().await?;
    let segments = campaign.smart_segments().get().await?;

    let mut counts = serde_json::Map::new();
    for status in [
        MessageStatus::Queued,
        MessageStatus::Sent,
        MessageStatus::Delivered,
        MessageStatus::Read,
        MessageStatus::Failed,
    ] {
        let count = campaign.messages().filter(Message::status.eq(status)).count().await?;
        counts.insert(
            serde_json::to_value(status)?.as_str().unwrap_or_default().to_owned(),
            count.into(),
        );
    }

    let messages = campaign
        .messages()
        .with(Message::contact)
        .order_by(Message::id.desc())
        .limit(100)
        .get()
        .await?;

    let sends_left = sending_limits::left(&company).await?;

    Ok(inertia::render(
        "Campaigns/Show",
        props! { campaign, template, lists, segments, counts, messages, sends_left, daily_limit => company.daily_template_limit },
    ))
}

pub async fn destroy(company: Company, campaign: Campaign) -> laravel::Result<Redirect> {
    campaign.delete().await?;

    inertia::flash("success", "Broadcast deleted.")?;

    Ok(redirect!(index, &company))
}

use laravel::auth::Authenticated;
use laravel::db::{self, Builder};
use laravel::inertia::{self, Page, props};
use laravel::model::{ModelList, create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::DateTime};
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::json;

use crate::actions::{campaign_summaries, sending_limits, templates};
use crate::http::handlers::contacts::{lists_in, tags_in};
use crate::http::handlers::conversations::media_in;
use crate::models::{
    Campaign, Company, Contact, ContactAttribute, ContactList, Message, MessageStatus, MessageTemplate, SmartSegment,
    Tag, TemplateStatus, TemplateValues, User,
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
    #[fill(skip)]
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(Tag::id, filter = Tag::company_id.eq(route::<Company>()))))]
    included_tag_ids: Vec<i64>,
    #[fill(skip)]
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(Tag::id, filter = Tag::company_id.eq(route::<Company>()))))]
    excluded_tag_ids: Vec<i64>,
    /// A local time in the company's timezone, such as `2026-12-29T09:00`.
    #[fill(skip)]
    #[validate(max_length(30))]
    scheduled_for: Option<String>,
    #[serde(default)]
    #[validate(max_items(3), each(min_value(1), max_value(168)))]
    retry_waits: Vec<i32>,
    #[validate(exists(Tag::id, filter = Tag::company_id.eq(route::<Company>())))]
    sent_tag_id: Option<i64>,
    #[validate(exists(Tag::id, filter = Tag::company_id.eq(route::<Company>())))]
    delivered_tag_id: Option<i64>,
    #[validate(exists(Tag::id, filter = Tag::company_id.eq(route::<Company>())))]
    read_tag_id: Option<i64>,
    #[validate(exists(Tag::id, filter = Tag::company_id.eq(route::<Company>())))]
    failed_tag_id: Option<i64>,
    #[serde(default)]
    unsubscribe_unreachable: bool,
    #[validate(min_value(1), max_value(168))]
    summary_after_hours: Option<i32>,
}

/// Narrows down the results of a broadcast.
#[laravel::query]
#[derive(Serialize)]
pub struct ResultFilters {
    #[validate(max_length(100))]
    search: Option<String>,
    status: Option<MessageStatus>,
}

impl ResultFilters {
    pub(super) fn apply(&self, campaign: &Campaign) -> Builder<Message> {
        campaign
            .messages()
            .when_some(self.status, |messages, status| {
                messages.filter(Message::status.eq(status))
            })
            .when_some(self.search.as_ref(), |messages, search| {
                let mut matches = Contact::name.contains(search);
                let digits = Contact::normalize_phone(search);
                if !digits.is_empty() {
                    matches |= Contact::phone.contains(&digits);
                }

                messages.has_where(Message::contact, matches)
            })
    }
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let campaigns = company
        .campaigns()
        .with(Campaign::message_template)
        .with_count(Campaign::messages)
        .latest(Campaign::created_at)
        .get()
        .await?;

    Ok(inertia::render(
        "Campaigns/Index",
        props! { campaigns, timezone => company.timezone },
    ))
}

pub async fn create(company: Company) -> laravel::Result<Page> {
    form(&company, None).await
}

pub async fn store(
    company: Company,
    user: Authenticated<User>,
    Valid(input): Valid<CampaignForm>,
) -> laravel::Result<Redirect> {
    check(&company, &input).await?;
    let scheduled_at = scheduled_at(&company, &input)?;

    let campaign = db::transaction(async |_| {
        let campaign = create!(Campaign {
            company: &company,
            user_id: user.id,
            scheduled_at: scheduled_at,
            ..&input
        })
        .await?;
        sync_audience(&campaign, &input).await?;

        Ok(campaign)
    })
    .await?;

    flash_saved(&campaign)?;

    Ok(redirect!(show, &company, &campaign))
}

pub async fn show(company: Company, campaign: Campaign, Query(filters): Query<ResultFilters>) -> laravel::Result<Page> {
    let template = MessageTemplate::find_or_fail(campaign.message_template_id).await?;
    let lists = campaign.contact_lists().get().await?;
    let segments = campaign.smart_segments().get().await?;
    let included_tags = campaign.included_tags().get().await?;
    let excluded_tags = campaign.excluded_tags().get().await?;

    let mut counts = serde_json::Map::new();
    for (status, count) in campaign_summaries::counts(&campaign).await? {
        counts.insert(
            serde_json::to_value(status)?.as_str().unwrap_or_default().to_owned(),
            count.into(),
        );
    }
    let retrying = campaign
        .messages()
        .filter(Message::retry_at.is_not_null())
        .count()
        .await?;

    let messages = filters
        .apply(&campaign)
        .with(Message::contact)
        .order_by(Message::id.desc())
        .paginate(25)
        .await?
        .with_query_string();

    let sends_left = sending_limits::left(&company).await?;

    Ok(inertia::render(
        "Campaigns/Show",
        props! {
            campaign, template, lists, segments, included_tags, excluded_tags, counts, retrying, messages, filters,
            sends_left,
            daily_limit => company.daily_template_limit,
            timezone => company.timezone,
        },
    ))
}

pub async fn edit(company: Company, campaign: Campaign) -> laravel::Result<Response> {
    if campaign.is_launched() {
        inertia::flash("error", "This broadcast has already been sent, so it can't be changed.")?;

        return Ok(redirect!(show, &company, &campaign).into_response());
    }

    Ok(form(&company, Some(&campaign)).await?.into_response())
}

pub async fn update(
    company: Company,
    user: Authenticated<User>,
    campaign: Campaign,
    Valid(input): Valid<CampaignForm>,
) -> laravel::Result<Redirect> {
    check(&company, &input).await?;
    let scheduled_at = scheduled_at(&company, &input)?;

    let changed = db::transaction(async |_| {
        let Some(mut campaign) = lock_unsent(&campaign).await? else {
            return Ok(false);
        };

        update!(campaign {
            user_id: user.id,
            scheduled_at: scheduled_at,
            launch_error: None::<String>,
            ..&input
        })
        .await?;
        sync_audience(&campaign, &input).await?;
        flash_saved(&campaign)?;

        Ok(true)
    })
    .await?;

    if !changed {
        inertia::flash("error", "This broadcast was sent before your changes were saved.")?;
    }

    Ok(redirect!(show, &company, &campaign))
}

pub async fn destroy(company: Company, campaign: Campaign) -> laravel::Result<Redirect> {
    campaign.delete().await?;

    inertia::flash("success", "Broadcast deleted.")?;

    Ok(redirect!(index, &company))
}

/// Loads the broadcast for a change, holding off any launch until the transaction ends. Returns `None` once it was sent.
pub(super) async fn lock_unsent(campaign: &Campaign) -> laravel::Result<Option<Campaign>> {
    Campaign::query()
        .filter(Campaign::id.eq(campaign.id) & Campaign::launched_at.is_null())
        .lock_for_update()
        .first()
        .await
}

async fn form(company: &Company, campaign: Option<&Campaign>) -> laravel::Result<Page> {
    let templates = company
        .message_templates()
        .filter(MessageTemplate::is_approved())
        .order_by(MessageTemplate::name)
        .get()
        .await?;
    let segments = company.smart_segments().order_by(SmartSegment::name).get().await?;
    let media_ids = templates
        .iter()
        .filter_map(|template| template.header_media_id)
        .chain(campaign.and_then(|campaign| campaign.header_media_id))
        .collect();

    let saved = match campaign {
        Some(campaign) => Some(json!({
            "contact_list_ids": campaign.contact_lists().get().await?.keys(),
            "smart_segment_ids": campaign.smart_segments().get().await?.keys(),
            "included_tag_ids": campaign.included_tags().get().await?.keys(),
            "excluded_tag_ids": campaign.excluded_tags().get().await?.keys(),
            "scheduled_for": match campaign.scheduled_at {
                Some(at) => Some(at.in_tz(&company.timezone)?.format("%Y-%m-%dT%H:%M")),
                None => None,
            },
        })),
        None => None,
    };

    Ok(inertia::render(
        "Campaigns/Form",
        props! {
            campaign => campaign,
            saved => saved,
            templates,
            segments,
            lists => lists_in(company.id).await?,
            tags => tags_in(company.id).await?,
            attribute_names => ContactAttribute::names_for(company.id).await?,
            media => media_in(company.id, media_ids).await?,
            timezone => company.timezone.clone(),
        },
    ))
}

async fn check(company: &Company, input: &CampaignForm) -> laravel::Result<()> {
    let template = MessageTemplate::find_or_fail(input.message_template_id).await?;

    if template.status != TemplateStatus::Approved {
        invalid!(message_template_id => "Only templates that Meta has approved can be broadcast.");
    }

    if input.body_params.len() != template.variable_count() {
        invalid!(body_params => format!("This template needs {} variable values.", template.variable_count()));
    }

    let values = TemplateValues {
        header_media_id: input.header_media_id,
        body_params: input.body_params.clone(),
        button_params: input.button_params.clone(),
    };
    templates::check_values(&template, &values).await?;
    templates::check_details(company.id, &values).await?;

    if input.contact_list_ids.is_empty() && input.smart_segment_ids.is_empty() {
        invalid!(contact_list_ids => "Choose at least one list or smart segment.");
    }

    if input
        .included_tag_ids
        .iter()
        .any(|id| input.excluded_tag_ids.contains(id))
    {
        invalid!(excluded_tag_ids => "A tag can't be both included and left out.");
    }

    Ok(())
}

fn scheduled_at(company: &Company, input: &CampaignForm) -> laravel::Result<Option<Timestamp>> {
    let Some(local) = &input.scheduled_for else {
        return Ok(None);
    };
    let Ok(local) = local.parse::<DateTime>() else {
        invalid!(scheduled_for => "Enter a date and time.");
    };

    let at = local.in_tz(&company.timezone)?.timestamp();
    if at <= laravel::now().timestamp() {
        invalid!(scheduled_for => format!("Choose a time in the future. It is now {} in {}.",
            laravel::now().in_tz(&company.timezone)?.format("%-d %b, %H:%M"), company.timezone));
    }

    Ok(Some(at))
}

async fn sync_audience(campaign: &Campaign, input: &CampaignForm) -> laravel::Result<()> {
    campaign.contact_lists().sync(&input.contact_list_ids).await?;
    campaign.smart_segments().sync(&input.smart_segment_ids).await?;
    campaign.included_tags().sync(&input.included_tag_ids).await?;
    campaign.excluded_tags().sync(&input.excluded_tag_ids).await?;

    Ok(())
}

fn flash_saved(campaign: &Campaign) -> laravel::Result<()> {
    inertia::flash(
        "success",
        if campaign.scheduled_at.is_some() {
            "Broadcast scheduled. You can change or cancel it until it starts."
        } else {
            "Broadcast saved. Review it, then send it."
        },
    )
}

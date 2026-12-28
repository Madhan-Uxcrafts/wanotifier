use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::templates;
use crate::http::handlers::api;
use crate::http::handlers::contacts::lists_in;
use crate::models::{
    Company, Contact, ContactList, MessageTemplate, TemplateStatus, Trigger, TriggerAudience, TriggerMapping,
    TriggerRequest, TriggerVariable,
};

const REQUESTS_PER_PAGE: u64 = 20;

#[laravel::input]
#[validate(authenticated)]
pub struct TriggerForm {
    #[validate(required, max_length(150))]
    title: String,
    #[validate(exists(MessageTemplate::id, filter = MessageTemplate::company_id.eq(route::<Company>())))]
    message_template_id: i64,
    #[serde(default)]
    active: bool,
    /// Up to a week.
    #[serde(default)]
    #[validate(min_value(0), max_value(10080))]
    delay_minutes: i32,
    audience: TriggerAudience,
    #[validate(max_length(30))]
    contact_phone: Option<String>,
    #[validate(exists(ContactList::id, filter = ContactList::company_id.eq(route::<Company>())))]
    contact_list_id: Option<i64>,
    #[serde(default)]
    mapping: TriggerMapping,
    #[serde(default)]
    #[validate(max_items(20))]
    variables: Vec<TriggerVariable>,
    #[validate(max_length(65536))]
    sample: Option<String>,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let triggers = company
        .triggers()
        .with(Trigger::message_template)
        .with_count(Trigger::trigger_requests)
        .order_by(Trigger::id.desc())
        .get()
        .await?;

    Ok(inertia::render("Triggers/Index", props! { triggers }))
}

pub async fn create(company: Company) -> laravel::Result<Page> {
    form(&company, None).await
}

pub async fn store(company: Company, Valid(input): Valid<TriggerForm>) -> laravel::Result<Redirect> {
    let (contact_id, contact_list_id) = audience(&company, &input).await?;
    check(&input).await?;

    let token = Trigger::new_token();
    let trigger = create!(Trigger {
        company: &company,
        title: input.title,
        message_template_id: input.message_template_id,
        token_hash: Trigger::hash(&token),
        token,
        active: input.active,
        delay_minutes: input.delay_minutes,
        audience: input.audience,
        contact_id,
        contact_list_id,
        mapping: input.mapping,
        variables: input.variables,
        sample: input.sample,
    })
    .await?;

    inertia::flash(
        "success",
        "Notification created. Copy its URL into the system that calls it.",
    )?;

    Ok(redirect!(show, &company, &trigger))
}

pub async fn show(trigger: Trigger) -> laravel::Result<Page> {
    let requests = trigger
        .trigger_requests()
        .order_by(TriggerRequest::id.desc())
        .paginate(REQUESTS_PER_PAGE)
        .await?;
    let url = route!(api::trigger_requests::store, trigger.token.as_str())?;
    let template = match trigger.message_template_id {
        Some(id) => MessageTemplate::find(id).await?,
        None => None,
    };
    let contact = match trigger.contact_id {
        Some(id) => Contact::find(id).await?,
        None => None,
    };
    let list = match trigger.contact_list_id {
        Some(id) => ContactList::find(id).await?,
        None => None,
    };

    Ok(inertia::render(
        "Triggers/Show",
        props! { trigger, url, template, contact, list, requests },
    ))
}

pub async fn edit(company: Company, trigger: Trigger) -> laravel::Result<Page> {
    form(&company, Some(trigger)).await
}

pub async fn update(
    company: Company,
    mut trigger: Trigger,
    Valid(input): Valid<TriggerForm>,
) -> laravel::Result<Redirect> {
    let (contact_id, contact_list_id) = audience(&company, &input).await?;
    check(&input).await?;

    update!(trigger {
        title: input.title,
        message_template_id: input.message_template_id,
        active: input.active,
        delay_minutes: input.delay_minutes,
        audience: input.audience,
        contact_id,
        contact_list_id,
        mapping: input.mapping,
        variables: input.variables,
        sample: input.sample,
    })
    .await?;

    inertia::flash("success", "Notification saved.")?;

    Ok(redirect!(show, &company, &trigger))
}

pub async fn destroy(company: Company, trigger: Trigger) -> laravel::Result<Redirect> {
    trigger.delete().await?;

    inertia::flash("success", "Notification deleted. Its URL no longer works.")?;

    Ok(redirect!(index, &company))
}

async fn form(company: &Company, trigger: Option<Trigger>) -> laravel::Result<Page> {
    let templates = company
        .message_templates()
        .filter(MessageTemplate::is_approved())
        .order_by(MessageTemplate::name)
        .get()
        .await?;
    let (contact_phone, last_request) = match &trigger {
        Some(trigger) => {
            let contact = match trigger.contact_id {
                Some(id) => Contact::find(id).await?,
                None => None,
            };
            let request = trigger
                .trigger_requests()
                .order_by(TriggerRequest::id.desc())
                .first()
                .await?;

            (
                contact.and_then(|contact| contact.phone),
                request.map(|request| request.payload),
            )
        }
        None => (None, None),
    };

    Ok(inertia::render(
        "Triggers/Form",
        props! {
            trigger,
            templates,
            lists => lists_in(company.id).await?,
            contact_phone,
            last_request,
        },
    ))
}

/// The fixed contact or list, which only the chosen audience needs.
async fn audience(company: &Company, input: &TriggerForm) -> laravel::Result<(Option<i64>, Option<i64>)> {
    match input.audience {
        TriggerAudience::Request => Ok((None, None)),
        TriggerAudience::Contact => {
            let phone = Contact::normalize_phone(input.contact_phone.as_deref().unwrap_or_default());

            match company.contacts().filter(Contact::phone.eq(&phone)).first().await? {
                Some(contact) => Ok((Some(contact.id), None)),
                None => invalid!(contact_phone => "None of your contacts has this number."),
            }
        }
        TriggerAudience::List => match input.contact_list_id {
            Some(id) => Ok((None, Some(id))),
            None => invalid!(contact_list_id => "Choose a list."),
        },
    }
}

async fn check(input: &TriggerForm) -> laravel::Result<()> {
    let template = MessageTemplate::find_or_fail(input.message_template_id).await?;
    if template.status != TemplateStatus::Approved {
        invalid!(message_template_id => "Choose a template that WhatsApp has approved.");
    }
    if !templates::needs_only_variables(&template).await? {
        invalid!(message_template_id => "This template needs a header file or button values, which a notification can't fill in.");
    }
    if input.variables.len() != template.variable_count() {
        invalid!(variables => format!("This template needs {} variable values.", template.variable_count()));
    }
    for (index, variable) in input.variables.iter().enumerate() {
        if is_blank(variable.path.as_ref()) && is_blank(variable.fallback.as_ref()) {
            invalid!(format!("variables.{index}") => "Choose a field, or enter a value to use every time.");
        }
    }

    if input.audience == TriggerAudience::Request && is_blank(input.mapping.phone.as_ref()) {
        invalid!("mapping.phone" => "Say which field holds the phone number.");
    }
    if let Some(sample) = &input.sample
        && !serde_json::from_str::<serde_json::Value>(sample).is_ok_and(|sample| sample.is_object())
    {
        invalid!(sample => "The sample must be a JSON object.");
    }

    Ok(())
}

fn is_blank(text: Option<&String>) -> bool {
    text.is_none_or(|text| text.trim().is_empty())
}

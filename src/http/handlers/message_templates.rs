use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Company, MessageTemplate, TemplateButton, TemplateCategory, TemplateStatus};

#[laravel::input(fills = MessageTemplate)]
#[validate(authenticated)]
pub struct TemplateForm {
    #[transform(lowercase)]
    #[validate(required, max_length(512), regex(r"\A[a-z0-9_]+\z"))]
    name: String,
    category: TemplateCategory,
    #[validate(required, max_length(15), regex(r"\A[a-z]{2,3}(_[A-Z]{2})?\z"))]
    language: String,
    #[validate(max_length(60))]
    header_text: Option<String>,
    #[validate(required, max_length(1024))]
    body: String,
    #[validate(max_length(60))]
    footer: Option<String>,
    #[serde(default)]
    #[validate(max_items(10))]
    buttons: Vec<TemplateButton>,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let templates = company
        .message_templates()
        .latest(MessageTemplate::created_at)
        .get()
        .await?;

    Ok(inertia::render("Templates/Index", props! { templates }))
}

pub async fn create() -> Page {
    inertia::render("Templates/Form", props! { template => None::<MessageTemplate> })
}

pub async fn store(company: Company, Valid(input): Valid<TemplateForm>) -> laravel::Result<Redirect> {
    ensure_unique_name(&company, &input.name, None).await?;

    let template = create!(MessageTemplate {
        company: &company,
        ..input
    })
    .await?;

    inertia::flash(
        "success",
        "Template saved as a draft. Submit it to Meta for approval when it's ready.",
    )?;

    Ok(redirect!(edit, &company, &template))
}

pub async fn edit(template: MessageTemplate) -> Page {
    inertia::render("Templates/Form", props! { template })
}

pub async fn update(
    company: Company,
    mut template: MessageTemplate,
    Valid(input): Valid<TemplateForm>,
) -> laravel::Result<Redirect> {
    if !is_editable(&template) {
        invalid!(name => "Templates that Meta is reviewing or has approved can't be changed. Create a new template instead.");
    }

    ensure_unique_name(&company, &input.name, Some(template.id)).await?;

    update!(template {
        status: TemplateStatus::Draft,
        rejection_reason: None::<String>,
        ..input
    })
    .await?;

    inertia::flash("success", "Template updated.")?;

    Ok(redirect!(edit, &company, &template))
}

pub async fn destroy(company: Company, template: MessageTemplate) -> laravel::Result<Redirect> {
    template.delete().await?;

    inertia::flash("success", "Template deleted.")?;

    Ok(redirect!(index, &company))
}

pub fn is_editable(template: &MessageTemplate) -> bool {
    matches!(template.status, TemplateStatus::Draft | TemplateStatus::Rejected)
}

async fn ensure_unique_name(company: &Company, name: &str, ignore: Option<i64>) -> laravel::Result<()> {
    let mut existing = company.message_templates().filter(MessageTemplate::name.eq(name));
    if let Some(id) = ignore {
        existing = existing.filter(MessageTemplate::id.ne(id));
    }

    if existing.exists().await? {
        invalid!(name => "Another template already uses this name.");
    }

    Ok(())
}

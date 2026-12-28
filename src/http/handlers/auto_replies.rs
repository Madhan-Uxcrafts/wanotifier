use std::collections::HashMap;

use laravel::db::{self, Json, col};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::templates;
use crate::http::handlers::conversations::media_in;
use crate::models::{
    AutoReply, AutoReplyRun, Company, ContactAttribute, MatchType, MediaFile, MessageContent, MessageTemplate,
    TemplateStatus, TemplateValues,
};

#[laravel::input]
#[validate(authenticated)]
pub struct AutoReplyForm {
    #[validate(required, max_items(20), each(max_length(100)))]
    keywords: Vec<String>,
    match_type: MatchType,
    content: Option<MessageContent>,
    #[validate(exists(MessageTemplate::id, filter = MessageTemplate::company_id.eq(route::<Company>())))]
    message_template_id: Option<i64>,
    header_media_id: Option<i64>,
    #[serde(default)]
    #[validate(max_items(20), each(max_length(1024)))]
    body_params: Vec<String>,
    #[serde(default)]
    #[validate(max_items(10), each(max_length(2000)))]
    button_params: Vec<String>,
    #[serde(default)]
    active: bool,
}

/// Exactly one of the two is set.
struct Answer {
    content: Option<MessageContent>,
    template: Option<(i64, TemplateValues)>,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let auto_replies = company
        .auto_replies()
        .with(AutoReply::message_template)
        .with_count(AutoReply::runs)
        .order_by(AutoReply::id)
        .get()
        .await?;

    let contact_counts: HashMap<i64, i64> = db::table("auto_reply_runs")
        .filter(col("company_id").eq(company.id))
        .group_by(["auto_reply_id"])
        .select(("auto_reply_id", col("contact_id").count_distinct().alias("contacts")))
        .get::<(i64, i64)>()
        .await?
        .into_iter()
        .collect();

    Ok(inertia::render(
        "AutoReplies/Index",
        props! { auto_replies, contact_counts },
    ))
}

pub async fn show(company: Company, auto_reply: AutoReply) -> laravel::Result<Page> {
    let runs = auto_reply
        .runs()
        .with(AutoReplyRun::contact)
        .order_by(AutoReplyRun::id.desc())
        .paginate(50)
        .await?;
    let contacts: i64 = db::table("auto_reply_runs")
        .filter(col("company_id").eq(company.id))
        .filter(col("auto_reply_id").eq(auto_reply.id))
        .value(col("contact_id").count_distinct())
        .await?
        .unwrap_or(0);

    Ok(inertia::render(
        "AutoReplies/Show",
        props! { auto_reply, runs, contacts },
    ))
}

pub async fn create(company: Company) -> laravel::Result<Page> {
    form(&company, None).await
}

pub async fn store(company: Company, Valid(input): Valid<AutoReplyForm>) -> laravel::Result<Redirect> {
    let keywords = distinct_keywords(&input.keywords)?;
    let (match_type, active) = (input.match_type, input.active);
    let answer = checked_answer(&company, input).await?;
    let (message_template_id, template_values) = answer.template.unzip();

    create!(AutoReply {
        company: &company,
        keywords: Json(keywords),
        match_type: match_type,
        content: answer.content,
        message_template_id: message_template_id,
        template_values: template_values,
        active: active,
    })
    .await?;

    inertia::flash("success", "Auto-reply saved.")?;

    Ok(redirect!(index, &company))
}

pub async fn edit(company: Company, auto_reply: AutoReply) -> laravel::Result<Page> {
    form(&company, Some(auto_reply)).await
}

pub async fn update(
    company: Company,
    mut auto_reply: AutoReply,
    Valid(input): Valid<AutoReplyForm>,
) -> laravel::Result<Redirect> {
    let keywords = distinct_keywords(&input.keywords)?;
    let (match_type, active) = (input.match_type, input.active);
    let answer = checked_answer(&company, input).await?;
    let (message_template_id, template_values) = answer.template.unzip();

    update!(auto_reply {
        keywords: Json(keywords),
        match_type: match_type,
        content: answer.content,
        message_template_id: message_template_id,
        template_values: template_values,
        active: active,
    })
    .await?;

    inertia::flash("success", "Auto-reply updated.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, auto_reply: AutoReply) -> laravel::Result<Redirect> {
    auto_reply.delete().await?;

    inertia::flash("success", "Auto-reply deleted.")?;

    Ok(redirect!(index, &company))
}

async fn form(company: &Company, auto_reply: Option<AutoReply>) -> laravel::Result<Page> {
    let templates = company
        .message_templates()
        .filter(MessageTemplate::is_approved())
        .order_by(MessageTemplate::name)
        .get()
        .await?;

    let mut media_ids: Vec<i64> = templates
        .iter()
        .filter_map(|template| template.header_media_id)
        .collect();
    if let Some(auto_reply) = &auto_reply {
        media_ids.extend(auto_reply.content.iter().filter_map(|content| Some(content.media()?.0)));
        media_ids.extend(
            auto_reply
                .template_values
                .iter()
                .filter_map(|values| values.header_media_id),
        );
    }
    let media: Vec<MediaFile> = media_in(company.id, media_ids).await?;

    Ok(inertia::render(
        "AutoReplies/Form",
        props! { auto_reply, templates, media, attribute_names => ContactAttribute::names_for(company.id).await? },
    ))
}

fn distinct_keywords(keywords: &[String]) -> laravel::Result<Vec<String>> {
    let mut distinct: Vec<String> = Vec::new();
    for keyword in keywords.iter().map(|keyword| keyword.trim()) {
        let is_known = distinct
            .iter()
            .any(|known| known.to_lowercase() == keyword.to_lowercase());
        if !keyword.is_empty() && !is_known {
            distinct.push(keyword.to_owned());
        }
    }

    if distinct.is_empty() {
        invalid!(keywords => "Add at least one keyword.");
    }

    Ok(distinct)
}

async fn checked_answer(company: &Company, input: AutoReplyForm) -> laravel::Result<Answer> {
    if let Some(id) = input.message_template_id {
        let template = MessageTemplate::find_or_fail(id).await?;
        if template.status != TemplateStatus::Approved {
            invalid!(message_template_id => "Only templates approved by Meta can be sent.");
        }

        let values = TemplateValues {
            header_media_id: input.header_media_id,
            body_params: input.body_params,
            button_params: input.button_params,
        };
        templates::check_values(&template, &values).await?;
        templates::check_details(company.id, &values).await?;

        return Ok(Answer {
            content: None,
            template: Some((id, values)),
        });
    }

    let Some(content) = input.content else {
        invalid!(content => "Choose what to answer with.");
    };
    let content = content.normalized();
    content.validate(company.id, "content").await?;

    Ok(Answer {
        content: Some(content),
        template: None,
    })
}

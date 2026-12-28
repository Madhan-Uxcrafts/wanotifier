use std::collections::HashMap;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Company, Direction, Message, MessageStatus, Role, TemplateSend};

#[laravel::query]
pub struct CompanySearch {
    #[validate(max_length(100))]
    search: Option<String>,
}

pub async fn index(Query(input): Query<CompanySearch>) -> laravel::Result<Page> {
    let search = input.search.unwrap_or_default();
    let mut companies = Company::query();
    if !search.is_empty() {
        companies = companies.filter(Company::name.contains(&search) | Company::slug.contains(&search));
    }

    let companies = companies
        .with(Company::users)
        .with_exists(Company::whatsapp_account)
        .with_count_where(
            Company::messages,
            Message::direction.eq(Direction::Outbound)
                & Message::status.is_in([MessageStatus::Sent, MessageStatus::Delivered, MessageStatus::Read])
                & Message::created_at.gt(laravel::now() - (30 * 24).hours()),
        )
        .order_by(Company::id.desc())
        .paginate(25)
        .await?
        .with_query_string();

    let mut used_today: HashMap<i64, i64> = HashMap::new();
    for send in TemplateSend::query()
        .filter(TemplateSend::company_id.is_in(companies.items().iter().map(|company| company.id)))
        .filter(TemplateSend::created_at.gt(laravel::now() - 24.hours()))
        .get()
        .await?
    {
        *used_today.entry(send.company_id).or_default() += send.messages;
    }

    // Not `companies`: that would replace the shared prop with the user's own companies...
    let results = companies.map(|company| {
        let owners: Vec<_> = company
            .users
            .iter()
            .filter(|user| user.join.role == Role::Owner)
            .map(|user| json!({ "name": user.name, "email": user.email }))
            .collect();

        json!({
            "id": company.id,
            "name": company.name,
            "slug": company.slug,
            "status": company.status,
            "owners": owners,
            "team_size": company.users.len(),
            "whatsapp_connected": company.whatsapp_account.exists(),
            "sent_last_30_days": company.messages.count(),
            "templates_today": used_today.get(&company.id).copied().unwrap_or(0),
            "daily_template_limit": company.daily_template_limit,
            "created_at": company.created_at,
        })
    });

    Ok(inertia::render("Admin/Companies", props! { results, search }))
}

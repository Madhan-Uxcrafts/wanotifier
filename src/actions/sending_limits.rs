use laravel::model::create;
use laravel::prelude::*;

use crate::models::{Company, TemplateSend};

#[derive(Debug, thiserror::Error)]
#[error(
    "This would send {requested} template messages, but the company can only send {left} more right now. Its limit is {limit} in any 24 hours."
)]
pub struct LimitReached {
    requested: i64,
    left: i64,
    limit: i64,
}

/// How many more template messages the company may send now. Replies within WhatsApp's 24-hour window don't count.
pub async fn left(company: &Company) -> laravel::Result<i64> {
    let used = TemplateSend::query()
        .filter(TemplateSend::company_id.eq(company.id))
        .filter(TemplateSend::created_at.gt(laravel::now() - 24.hours()))
        .sum(TemplateSend::messages)
        .await?
        .unwrap_or(0);

    Ok((company.daily_template_limit - used).max(0))
}

/// Takes the messages out of the company's allowance, or fails with `LimitReached`, and returns the locked company.
/// Call it in a transaction, so that two sends at once can't both use the same allowance.
pub async fn reserve(company_id: i64, messages: i64) -> laravel::Result<Company> {
    let company = Company::query()
        .filter(Company::id.eq(company_id))
        .lock_for_update()
        .first_or_fail()
        .await?;
    let left = left(&company).await?;

    if messages > left {
        return Err(LimitReached {
            requested: messages,
            left,
            limit: company.daily_template_limit,
        }
        .into());
    }

    create!(TemplateSend { company_id, messages }).await?;

    Ok(company)
}

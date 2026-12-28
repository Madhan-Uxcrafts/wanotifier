use laravel::auth::Authenticated;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::{Company, CompanyPolicy, User};

/// Lets only the members of the company in the URL through. Everyone else sees a 404.
#[middleware]
pub async fn ensure_company_member(
    user: Authenticated<User>,
    company: Company,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    user.authorize(CompanyPolicy::view, &company).await?;

    Ok(next.run(request).await)
}

#[middleware]
pub async fn ensure_company_manager(
    user: Authenticated<User>,
    company: Company,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    user.authorize(CompanyPolicy::manage, &company).await?;

    Ok(next.run(request).await)
}

#[middleware]
pub async fn ensure_company_owner(
    user: Authenticated<User>,
    company: Company,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    user.authorize(CompanyPolicy::connect_whatsapp, &company).await?;

    Ok(next.run(request).await)
}

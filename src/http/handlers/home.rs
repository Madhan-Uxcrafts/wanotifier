use laravel::auth::Authenticated;
use laravel::inertia;
use laravel::prelude::*;

use crate::http::handlers::admin::companies;
use crate::http::handlers::dashboard;
use crate::models::User;

#[laravel::auth::page(home)]
pub async fn show(user: Authenticated<User>) -> laravel::Result<Response> {
    Ok(match user.home_company().await? {
        Some(company) => redirect!(dashboard::show, &company).into_response(),
        None if user.is_super_admin => redirect!(companies::index).into_response(),
        None => inertia::render("Auth/NoCompany", ()).into_response(),
    })
}

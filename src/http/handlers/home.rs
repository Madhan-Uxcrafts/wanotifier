use laravel::auth::Authenticated;
use laravel::prelude::*;

use crate::http::handlers::dashboard;
use crate::models::User;

#[laravel::auth::page(home)]
pub async fn show(user: Authenticated<User>) -> laravel::Result<Redirect> {
    let company = user.home_company().await?.or_abort(403)?;

    Ok(redirect!(dashboard::show, &company))
}

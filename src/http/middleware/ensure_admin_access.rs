use laravel::auth::Authenticated;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::User;

/// Everyone else sees a 404, as if the admin area didn't exist.
#[middleware]
pub async fn ensure_super_admin(user: Authenticated<User>, request: Request, next: Next) -> laravel::Result<Response> {
    laravel::abort_unless(user.is_super_admin, 404)?;

    Ok(next.run(request).await)
}

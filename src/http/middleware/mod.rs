mod ensure_admin_access;
mod ensure_company_access;
mod handle_inertia_requests;

use laravel::http::{Next, middleware};
use laravel::prelude::*;

pub use ensure_admin_access::ensure_super_admin;
pub use ensure_company_access::{ensure_company_manager, ensure_company_member, ensure_company_owner};
pub use handle_inertia_requests::HandleInertiaRequests;

#[middleware]
pub async fn example_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}

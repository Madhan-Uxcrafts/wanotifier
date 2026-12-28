use laravel::inertia::{self, Page, props};

use crate::models::AdminAction;

pub async fn index() -> laravel::Result<Page> {
    let actions = AdminAction::query()
        .order_by(AdminAction::id.desc())
        .paginate(50)
        .await?;

    Ok(inertia::render("Admin/Actions", props! { actions }))
}

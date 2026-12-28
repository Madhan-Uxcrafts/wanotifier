use laravel::inertia::{self, Page, props};
use laravel::url;

pub async fn show() -> Page {
    inertia::render("Integrations/ApiDocs", props! { api_url => url::to("/api") })
}

use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::whatsapp_webhooks;

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route.get("/webhooks/whatsapp/{company}", whatsapp_webhooks::show);
    route.post("/webhooks/whatsapp/{company}", whatsapp_webhooks::store);
}

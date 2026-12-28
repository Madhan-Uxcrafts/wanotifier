use laravel::auth::Authenticate;
use laravel::http::middleware::{LimitBody, Throttle};
use laravel::prelude::*;
use serde_json::json;

use crate::http::guards::ApiKeys;
use crate::http::handlers::{api, whatsapp_webhooks};

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route.get("/webhooks/whatsapp/{company}", whatsapp_webhooks::show);
    route.post("/webhooks/whatsapp/{company}", whatsapp_webhooks::store);

    route
        .post("/triggers/{token}", api::trigger_requests::store)
        .middleware(LimitBody::bytes(256 * 1024));

    route
        .prefix("/v1")
        .middleware((Authenticate::via::<ApiKeys>(), Throttle::per_minute(120).bucket("api")))
        .group(|route| {
            route.get("/contacts", api::contacts::index);
            route.post("/contacts", api::contacts::store);
            route.get("/contacts/{contact}", api::contacts::show);
            route.get("/lists", api::contact_lists::index);
            route.get("/tags", api::tags::index);
            route.post("/messages", api::messages::store);
            route.get("/messages/{message}", api::messages::show);
        });
}

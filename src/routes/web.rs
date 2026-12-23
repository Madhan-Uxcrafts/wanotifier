use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;
use laravel::routing::resource;

use crate::http::handlers::{
    auto_replies, campaign_launches, campaigns, contact_imports, contact_lists, contacts, conversation_replies,
    conversations, dashboard, message_templates, sessions, tags, template_submissions, template_syncs,
};

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/", dashboard::show);
        route.post("/logout", sessions::destroy);

        resource!(conversations);
        route.post("/conversations/{conversation}/replies", conversation_replies::store);

        route.get("/contacts/import", contact_imports::create);
        route.post("/contacts/import", contact_imports::store);
        resource!(contacts);
        resource!(contact_lists);
        resource!(tags);

        route.post("/message-templates/sync", template_syncs::store);
        resource!(message_templates);
        route.post(
            "/message-templates/{message_template}/submission",
            template_submissions::store,
        );

        resource!(campaigns);
        route.post("/campaigns/{campaign}/launch", campaign_launches::store);

        resource!(auto_replies);
    });

    route.fallback(async || laravel::abort(404));
}

use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;
use laravel::routing::resource;

use crate::http::handlers::{
    auto_replies, campaign_launches, campaigns, contact_imports, contact_lists, contacts, conversation_replies,
    conversations, dashboard, home, message_templates, sessions, tags, template_submissions, template_syncs,
};
use crate::http::middleware::{ensure_company_manager, ensure_company_member};

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/", home::show);
        route.post("/logout", sessions::destroy);
    });

    route
        .prefix("/{company}")
        .middleware((Authenticate, ensure_company_member))
        .scope_bindings()
        .group(|route| {
            route.get("/", dashboard::show);

            resource!(conversations);
            route.post("/conversations/{conversation}/replies", conversation_replies::store);

            resource!(contacts::{index, create, store, edit, update});
            resource!(contact_lists::{index});
            resource!(tags::{index});
            resource!(message_templates::{index});
            resource!(campaigns::{index, show});
            resource!(auto_replies::{index});

            route.middleware(ensure_company_manager).group(manager_routes);
        });

    route.fallback(async || laravel::abort(404));
}

/// What only a company's owners and admins may do.
fn manager_routes(route: &mut Router) {
    route.get("/contacts/import", contact_imports::create);
    route.post("/contacts/import", contact_imports::store);
    resource!(contacts::{destroy});
    resource!(contact_lists::{store, update, destroy});
    resource!(tags::{store, update, destroy});

    route.post("/message-templates/sync", template_syncs::store);
    resource!(message_templates::{create, store, edit, update, destroy});
    route.post(
        "/message-templates/{message_template}/submission",
        template_submissions::store,
    );

    resource!(campaigns::{create, store, destroy});
    route.post("/campaigns/{campaign}/launch", campaign_launches::store);

    resource!(auto_replies::{create, store, edit, update, destroy});
}

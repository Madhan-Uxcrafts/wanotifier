use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::{LimitUploads, Throttle};
use laravel::prelude::*;
use laravel::rate_limit::Limit;
use laravel::routing::resource;

use crate::http::handlers::{
    admin, api_docs, api_keys, auto_replies, automation_activations, automations, campaign_audiences, campaign_exports,
    campaign_launches, campaign_schedules, campaigns, chat_notifications, chatbots, company_settings,
    contact_bulk_actions, contact_exports, contact_imports, contact_lists, contact_template_messages, contacts,
    conversation_replies, conversation_takeovers, conversations, dashboard, email_verifications, home, inbox_settings,
    integrations, invitation_acceptances, invitations, invited_accounts, media_files, members, message_prices,
    message_templates, password_reset_links, password_resets, quick_replies, registrations, report_exports, reports,
    sequence_activations, sequence_enrollments, sequences, sessions, smart_segment_previews, smart_segments, tags,
    team_performance, teams, template_submissions, template_syncs, trigger_tokens, triggers, webhook_delivery_retries,
    webhooks, whatsapp_account,
};
use crate::http::middleware::{
    ensure_company_manager, ensure_company_member, ensure_company_owner, ensure_super_admin,
};

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);

        route.get("/register", registrations::create);
        route
            .post("/register", registrations::store)
            .middleware(Throttle::per_minute(10).and(Limit::per_hour(30)).bucket("register"));

        route.get("/forgot-password", password_reset_links::create);
        route
            .post("/forgot-password", password_reset_links::store)
            .middleware(Throttle::per_minute(6).bucket("forgot-password"));
        route.get("/reset-password/{token}", password_resets::create);
        route
            .post("/reset-password", password_resets::store)
            .middleware(Throttle::per_minute(6).bucket("reset-password"));

        route
            .post("/invitations/{token}/account", invited_accounts::store)
            .middleware(Throttle::per_minute(10).bucket("invited-account"));
    });

    route.get("/invitations/{token}", invitations::show);

    route.middleware(Authenticate).group(|route| {
        route.get("/", home::show).middleware(RequireVerifiedEmail);
        route.post("/logout", sessions::destroy);

        route.get("/verify-email", email_verifications::create);
        route
            .post("/verify-email", email_verifications::store)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", email_verifications::show)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));

        route.get("/invitations/{token}/acceptance", invitation_acceptances::create);
        route.post("/invitations/{token}/acceptance", invitation_acceptances::store);
    });

    route
        .prefix("/admin")
        .middleware((Authenticate, RequireVerifiedEmail, ensure_super_admin))
        .group(|route| {
            route.get("/", admin::companies::index);
            route.get("/actions", admin::actions::index);
            route.put("/companies/{company}/limit", admin::company_limits::update);
            route.post("/companies/{company}/suspension", admin::company_suspensions::store);
            route.delete("/companies/{company}/suspension", admin::company_suspensions::destroy);
        });

    route
        .prefix("/{company}")
        .middleware((Authenticate, RequireVerifiedEmail, ensure_company_member))
        .scope_bindings()
        .group(|route| {
            route.get("/", dashboard::show);

            resource!(conversations);
            route.post("/conversations/{conversation}/replies", conversation_replies::store);
            route.post("/conversations/{conversation}/takeover", conversation_takeovers::store);
            route.delete(
                "/conversations/{conversation}/takeover",
                conversation_takeovers::destroy,
            );

            route.post("/contacts/bulk-actions", contact_bulk_actions::store);
            route.post(
                "/contacts/{contact}/template-messages",
                contact_template_messages::store,
            );
            resource!(contacts::{index, store, edit, update});
            resource!(contact_lists::{index});
            resource!(tags::{index});
            resource!(smart_segments::{index});
            resource!(message_templates::{index});
            resource!(campaigns::{index, show});
            resource!(auto_replies::{index, show});
            resource!(automations::{index, show});
            resource!(quick_replies::{index});
            resource!(sequences::{index, show});
            resource!(media_files::{show});
            resource!(chat_notifications::{edit, update}).single();
            route.middleware(LimitUploads::megabytes(101)).group(|route| {
                resource!(media_files::{store});
            });

            route.middleware(ensure_company_manager).group(manager_routes);

            resource!(whatsapp_account).single().middleware(ensure_company_owner);
        });

    route.fallback(async || laravel::abort(404));
}

/// What only a company's owners and admins may do.
fn manager_routes(route: &mut Router) {
    route.get("/contacts/export", contact_exports::show);
    route.middleware(LimitUploads::megabytes(17)).group(|route| {
        resource!(contact_imports);
    });
    resource!(contacts::{destroy});
    resource!(contact_lists::{store, update, destroy});
    resource!(tags::{store, update, destroy});
    route.post("/smart-segments/preview", smart_segment_previews::store);
    resource!(smart_segments::{store, update, destroy});

    route.post("/message-templates/sync", template_syncs::store);
    resource!(message_templates::{create, store, edit, update, destroy});
    route.post(
        "/message-templates/{message_template}/submission",
        template_submissions::store,
    );

    route.post("/campaigns/audience", campaign_audiences::store);
    resource!(campaigns::{create, store, edit, update, destroy});
    route.post("/campaigns/{campaign}/launch", campaign_launches::store);
    route.delete("/campaigns/{campaign}/schedule", campaign_schedules::destroy);
    route.get("/campaigns/{campaign}/export", campaign_exports::show);

    resource!(auto_replies::{create, store, edit, update, destroy});
    resource!(automations::{edit, update});
    route.post("/automations/{automation}/activation", automation_activations::store);
    route.delete("/automations/{automation}/activation", automation_activations::destroy);
    resource!(quick_replies::{store, update, destroy});
    chatbot_routes(route);

    resource!(sequences::{create, store, edit, update, destroy});
    route.post("/sequences/{sequence}/activation", sequence_activations::store);
    route.delete("/sequences/{sequence}/activation", sequence_activations::destroy);
    route.post("/sequences/{sequence}/enrollments", sequence_enrollments::store);
    route.delete(
        "/sequences/{sequence}/enrollments/{sequence_enrollment}",
        sequence_enrollments::destroy,
    );

    route.get("/integrations", integrations::index);
    route.get("/integrations/api", api_docs::show);
    resource!(api_keys::{store, destroy});
    resource!(triggers);
    route.post("/triggers/{trigger}/token", trigger_tokens::store);
    resource!(webhooks::{index, store, show, update, destroy});
    route.post(
        "/webhooks/{webhook}/deliveries/{webhook_delivery}/retry",
        webhook_delivery_retries::store,
    );

    route.get("/reports", reports::index);
    route.get("/reports/prices", message_prices::edit);
    route.put("/reports/prices", message_prices::update);
    route.get("/reports/{report}", reports::show);
    route.get("/reports/{report}/{table}/export", report_exports::show);

    resource!(company_settings::{edit, update}).single();
    resource!(inbox_settings::{edit, update}).single();
    route.get("/reports/team", team_performance::show);

    resource!(teams::{index, store, update, destroy});
    route.get("/members", members::index);
    route.put("/members/{user}", members::update);
    route.delete("/members/{user}", members::destroy);
    route
        .post("/invitations", invitations::store)
        .middleware(Throttle::per_minute(10).and(Limit::per_day(100)).bucket("invitations"));
    route.delete("/invitations/{invitation}", invitations::destroy);
}

fn chatbot_routes(route: &mut Router) {
    route.post("/chatbots/match", chatbots::matches::store);
    route.middleware(LimitUploads::megabytes(1)).group(|route| {
        route.post("/chatbots/import", chatbots::imports::store);
    });
    resource!(chatbots::{index, store, show, edit, update, destroy});
    route.put("/chatbots/{chatbot}/draft", chatbots::drafts::update);
    route.post("/chatbots/{chatbot}/publication", chatbots::publications::store);
    route.post("/chatbots/{chatbot}/activation", chatbots::activations::store);
    route.delete("/chatbots/{chatbot}/activation", chatbots::activations::destroy);
    route.post("/chatbots/{chatbot}/copy", chatbots::copies::store);
    route.get("/chatbots/{chatbot}/export", chatbots::exports::show);
    route.post("/chatbots/{chatbot}/rehearsal", chatbots::rehearsals::store);
    route.get(
        "/chatbots/{chatbot}/sessions/{chatbot_session}",
        chatbots::sessions::show,
    );
}

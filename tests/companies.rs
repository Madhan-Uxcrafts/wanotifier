use app::models::{
    AutoReply, Campaign, Company, Contact, ContactImport, ContactList, Conversation, Direction, Message, MessageStatus,
    MessageTemplate, Role, SmartSegment, Tag, User, WhatsAppAccount,
};
use laravel::db::{self, Json};
use laravel::http::{Method, client::Attachment};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_user_can_hold_a_different_role_in_each_company(_app: Application) -> laravel::Result<()> {
    let acme = Company::factory().create().await?;
    let globex = Company::factory().create().await?;
    let user = User::factory()
        .member_of(&acme, Role::Owner)
        .member_of(&globex, Role::Agent)
        .create()
        .await?;

    let companies = user
        .companies()
        .joined()
        .query(|companies| companies.order_by(Company::id))
        .get()
        .await?;
    let roles: Vec<(i64, Role)> = companies
        .iter()
        .map(|company| (company.id, company.join.role))
        .collect();

    assert_eq!(roles, [(acme.id, Role::Owner), (globex.id, Role::Agent)]);
    assert_eq!(user.home_company().await?.map(|company| company.id), Some(acme.id));

    Ok(())
}

#[laravel::test]
async fn companies_can_reuse_each_others_phones_and_names(app: Application) -> laravel::Result<()> {
    for _ in 0..2 {
        let company = Company::factory().create().await?;
        create!(Contact {
            company: &company,
            name: "Asha",
            phone: "919876543210"
        })
        .await?;
        create!(ContactList {
            company: &company,
            name: "Customers"
        })
        .await?;
        create!(Tag {
            company: &company,
            name: "VIP",
            color: "sky"
        })
        .await?;
        create!(MessageTemplate::factory() { company: &company, name: "welcome" }).await?;

        assert!(
            create!(Contact {
                company: &company,
                name: "Asha again",
                phone: "919876543210"
            })
            .await
            .is_err()
        );
    }

    app.assert_database_count("contacts", 2).await;

    Ok(())
}

#[laravel::test]
async fn new_records_belong_to_the_signed_in_users_company(app: Application) -> laravel::Result<()> {
    Company::factory().create().await?;
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let contact = Contact::factory().recycle(&company).create().await?;

    for (uri, input) in [
        (
            "contacts",
            json!({ "first_name": "Asha", "phone": "919876543210", "list_ids": [list.id] }),
        ),
        (
            "smart-segments",
            json!({ "name": "VIPs", "filters": [{ "conditions": [{ "field": "tag", "operator": "equals", "value": "1" }] }] }),
        ),
        ("contact-lists", json!({ "name": "Leads" })),
        ("tags", json!({ "name": "VIP", "color": "sky" })),
        (
            "auto-replies",
            json!({ "keywords": ["hi"], "match_type": "exact", "content": { "type": "text", "body": "Hello" } }),
        ),
        (
            "message-templates",
            json!({ "name": "offer", "category": "marketing", "language": "en_US", "body": "Hi" }),
        ),
        (
            "campaigns",
            json!({
                "title": "Diwali",
                "message_template_id": template.id,
                "body_params": ["{name}"],
                "contact_list_ids": [list.id],
            }),
        ),
        ("conversations", json!({ "contact_id": contact.id })),
    ] {
        app.post(format!("/{}/{uri}", company.slug))
            .acting_as(&user)
            .json(input)
            .await
            .assert_redirect();
    }

    let owned = company.id;
    assert_eq!(Contact::query().filter(Contact::company_id.eq(owned)).count().await?, 2);
    assert_eq!(
        ContactList::query()
            .filter(ContactList::company_id.eq(owned))
            .count()
            .await?,
        2
    );
    assert_eq!(Tag::query().filter(Tag::company_id.eq(owned)).count().await?, 1);
    assert_eq!(
        SmartSegment::query()
            .filter(SmartSegment::company_id.eq(owned))
            .count()
            .await?,
        1
    );
    assert_eq!(
        AutoReply::query()
            .filter(AutoReply::company_id.eq(owned))
            .count()
            .await?,
        1
    );
    assert_eq!(
        MessageTemplate::query()
            .filter(MessageTemplate::company_id.eq(owned))
            .count()
            .await?,
        2
    );
    assert_eq!(
        Campaign::query().filter(Campaign::company_id.eq(owned)).count().await?,
        1
    );
    assert_eq!(
        Conversation::query()
            .filter(Conversation::company_id.eq(owned))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn an_import_never_renames_another_companys_contact(app: Application) -> laravel::Result<()> {
    let other = Company::factory().create().await?;
    let theirs = create!(Contact {
        company: &other,
        name: "Their Name",
        phone: "919876543210"
    })
    .await?;
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;

    let list = ContactList::factory().recycle(&company).create().await?;

    app.post(format!("/{}/contact-imports", company.slug))
        .acting_as(&user)
        .attach(
            "file",
            Attachment::from_data(b"Name,Phone\nOur Name,919876543210\n".to_vec(), "contacts.csv"),
        )
        .form([("contact_list_id", list.id.to_string().as_str())])
        .await
        .assert_redirect();
    let import = ContactImport::query().first_or_fail().await?;
    app.put(format!("/{}/contact-imports/{}", company.slug, import.id))
        .acting_as(&user)
        .json(json!({ "mapping": ["first_name", "phone"] }))
        .await
        .assert_redirect_to(format!("/{}/contact-imports", company.slug));

    assert_eq!(Contact::find_or_fail(theirs.id).await?.name, "Their Name");
    app.assert_database_has("contacts", json!({ "company_id": company.id, "name": "Our Name" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn whatsapp_credentials_are_encrypted_and_never_serialized(_app: Application) -> laravel::Result<()> {
    let account = create!(WhatsAppAccount::factory() { access_token: "secret-token" }).await?;

    let stored: String = db::table("whatsapp_accounts")
        .value("access_token")
        .await?
        .unwrap_or_default();
    assert!(!stored.is_empty() && !stored.contains("secret-token"));

    let account = WhatsAppAccount::find_or_fail(account.id).await?;
    assert_eq!(account.access_token.as_str(), "secret-token");

    let json = serde_json::to_value(&account)?;
    assert!(json.get("access_token").is_none() && json.get("app_secret").is_none());

    Ok(())
}

#[laravel::test]
async fn users_create_joins_an_existing_company_only_by_its_address(app: Application) -> laravel::Result<()> {
    for (email, company) in [
        ("asha@example.com", r#""Acme Traders""#),
        ("ravi@example.com", "acme-traders --join"),
    ] {
        app.command(&format!(r#"users:create "Team Member" {email} {company}"#))
            .expects_password("Choose a password", "a-test-password")
            .await
            .assert_successful();
    }

    // A company that merely shares the name may belong to someone else...
    app.command(r#"users:create "Stranger" stranger@example.com "Acme Traders""#)
        .await;
    app.command(r#"users:create "Lost" lost@example.com "Unknown" --join"#)
        .await;

    let company = Company::first_where(Company::slug.eq("acme-traders"))
        .await?
        .expect("the company was created");
    let members = company
        .users()
        .joined()
        .query(|users| users.order_by(User::id))
        .get()
        .await?;
    let roles: Vec<Role> = members.iter().map(|user| user.join.role).collect();

    assert_eq!(roles, [Role::Owner, Role::Agent]);
    app.assert_database_count("companies", 1).await;
    app.assert_database_count("users", 2).await;

    Ok(())
}

#[laravel::test]
async fn members_only_reach_their_own_companies(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let theirs = Company::factory().create().await?;
    let suspended = Company::factory().suspended().create().await?;
    let user = User::factory()
        .member_of(&company, Role::Owner)
        .member_of(&suspended, Role::Owner)
        .create()
        .await?;

    for (slug, status) in [(&company.slug, 200), (&theirs.slug, 404), (&suspended.slug, 403)] {
        for page in ["", "/contacts", "/conversations", "/campaigns/create"] {
            app.get(format!("/{slug}{page}"))
                .acting_as(&user)
                .await
                .assert_status(status);
        }
    }

    app.post(format!("/{}/tags", theirs.slug))
        .acting_as(&user)
        .json(json!({ "name": "VIP", "color": "sky" }))
        .await
        .assert_status(404);
    app.assert_database_count("tags", 0).await;

    app.get(format!("/{}/contacts", company.slug))
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn pages_only_show_the_companys_own_records(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Owner).create().await?;
    let conversation = Conversation::factory().recycle(&company).create().await?;
    let theirs = Records::create().await?;
    User::factory().member_of(&theirs.company, Role::Agent).create().await?;

    for (page, prop, count) in [
        ("contacts", "contacts.data", 1),
        ("contacts", "lists", 0),
        ("contacts", "tags", 0),
        ("contacts", "templates", 0),
        ("contacts", "attribute_names", 0),
        ("contact-imports", "imports.data", 0),
        ("contact-imports", "lists", 0),
        ("contact-imports", "tags", 0),
        ("smart-segments", "segments", 0),
        ("smart-segments", "lists", 0),
        ("campaigns/create", "segments", 0),
        ("contact-lists", "lists", 0),
        ("tags", "tags", 0),
        ("message-templates", "templates", 0),
        ("campaigns", "campaigns", 0),
        ("campaigns/create", "templates", 0),
        ("campaigns/create", "lists", 0),
        ("campaigns/create", "tags", 0),
        ("campaigns/create", "attribute_names", 0),
        ("auto-replies", "auto_replies", 0),
        ("conversations?view=all", "conversations.data", 1),
        ("", "campaigns", 0),
    ] {
        app.get(format!("/{}/{page}", company.slug).trim_end_matches('/'))
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .has_count(prop, count);
    }

    app.get(format!("/{}/conversations/{}", company.slug, conversation.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("users", 1)
        .has_count("templates", 0);

    Ok(())
}

#[laravel::test]
async fn totals_only_count_the_companys_own_records(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    Records::create().await?;

    app.get(format!("/{}", company.slug))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unreadConversations", 0)
        .equals(
            "stats",
            json!({
                "contacts": 0,
                "subscribed": 0,
                "approved_templates": 0,
                "sent": 0,
                "delivered": 0,
                "read": 0,
                "failed": 0,
                "received": 0,
                "open_conversations": 0,
            }),
        );

    app.get(format!("/{}/conversations", company.slug))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("counts", json!({ "open": 0, "mine": 0, "unassigned": 0, "unread": 0 }));

    Ok(())
}

#[laravel::test]
async fn another_companys_records_cannot_be_opened_or_changed(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Owner).create().await?;
    let theirs = Records::create().await?;
    let contact = json!({ "first_name": "Changed", "phone": "919812345678" });
    let template = json!({ "name": "changed", "category": "utility", "language": "en_US", "body": "Changed" });
    let auto_reply =
        json!({ "keywords": ["changed"], "match_type": "exact", "content": { "type": "text", "body": "Changed" } });

    for (method, uri, input) in [
        (Method::GET, format!("contacts/{}/edit", theirs.contact.id), json!({})),
        (Method::PUT, format!("contacts/{}", theirs.contact.id), contact),
        (Method::DELETE, format!("contacts/{}", theirs.contact.id), json!({})),
        (
            Method::POST,
            format!("contacts/{}/template-messages", theirs.contact.id),
            json!({ "message_template_id": theirs.template.id, "body_params": ["Asha"] }),
        ),
        (
            Method::GET,
            format!("contact-imports/{}/edit", theirs.import.id),
            json!({}),
        ),
        (
            Method::PUT,
            format!("contact-imports/{}", theirs.import.id),
            json!({ "mapping": ["phone"] }),
        ),
        (
            Method::PUT,
            format!("smart-segments/{}", theirs.segment.id),
            json!({ "name": "Changed", "filters": [{ "conditions": [{ "field": "tag", "operator": "equals", "value": "1" }] }] }),
        ),
        (
            Method::DELETE,
            format!("smart-segments/{}", theirs.segment.id),
            json!({}),
        ),
        (
            Method::PUT,
            format!("contact-lists/{}", theirs.list.id),
            json!({ "name": "Changed" }),
        ),
        (Method::DELETE, format!("contact-lists/{}", theirs.list.id), json!({})),
        (
            Method::PUT,
            format!("tags/{}", theirs.tag.id),
            json!({ "name": "Changed", "color": "sky" }),
        ),
        (Method::DELETE, format!("tags/{}", theirs.tag.id), json!({})),
        (
            Method::GET,
            format!("message-templates/{}/edit", theirs.template.id),
            json!({}),
        ),
        (
            Method::PUT,
            format!("message-templates/{}", theirs.template.id),
            template,
        ),
        (
            Method::DELETE,
            format!("message-templates/{}", theirs.template.id),
            json!({}),
        ),
        (
            Method::POST,
            format!("message-templates/{}/submission", theirs.template.id),
            json!({}),
        ),
        (Method::GET, format!("campaigns/{}", theirs.campaign.id), json!({})),
        (Method::DELETE, format!("campaigns/{}", theirs.campaign.id), json!({})),
        (Method::GET, format!("campaigns/{}/edit", theirs.campaign.id), json!({})),
        (
            Method::PUT,
            format!("campaigns/{}", theirs.campaign.id),
            json!({ "title": "Changed" }),
        ),
        (
            Method::DELETE,
            format!("campaigns/{}/schedule", theirs.campaign.id),
            json!({}),
        ),
        (
            Method::GET,
            format!("campaigns/{}/export", theirs.campaign.id),
            json!({}),
        ),
        (
            Method::POST,
            format!("campaigns/{}/launch", theirs.campaign.id),
            json!({}),
        ),
        (
            Method::GET,
            format!("auto-replies/{}/edit", theirs.auto_reply.id),
            json!({}),
        ),
        (
            Method::PUT,
            format!("auto-replies/{}", theirs.auto_reply.id),
            auto_reply,
        ),
        (
            Method::DELETE,
            format!("auto-replies/{}", theirs.auto_reply.id),
            json!({}),
        ),
        (
            Method::GET,
            format!("conversations/{}", theirs.conversation.id),
            json!({}),
        ),
        (
            Method::PUT,
            format!("conversations/{}", theirs.conversation.id),
            json!({ "status": "closed" }),
        ),
        (
            Method::POST,
            format!("conversations/{}/replies", theirs.conversation.id),
            json!({ "body": "Hi" }),
        ),
    ] {
        let uri = format!("/{}/{uri}", company.slug);
        let request = match method {
            Method::GET => app.get(&uri),
            Method::PUT => app.put(&uri).json(input),
            Method::POST => app.post(&uri).json(input),
            _ => app.delete(&uri),
        };
        let status = request.acting_as(&user).await.status();

        assert_eq!(status, 404, "{method} {uri}");
    }

    app.assert_model_exists(&theirs.contact).await;
    assert!(Conversation::find_or_fail(theirs.conversation.id).await?.unread);

    Ok(())
}

#[laravel::test]
async fn forms_refuse_another_companys_records(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Owner).create().await?;
    let conversation = Conversation::factory().recycle(&company).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;
    let theirs = Records::create().await?;
    let outsider = User::factory().member_of(&theirs.company, Role::Agent).create().await?;

    for (uri, input, error) in [
        (
            "contacts".to_owned(),
            json!({ "first_name": "Asha", "phone": "919812345678", "list_ids": [theirs.list.id] }),
            "list_ids.0",
        ),
        (
            "contacts".to_owned(),
            json!({ "first_name": "Asha", "phone": "919812345678", "tag_ids": [theirs.tag.id] }),
            "tag_ids.0",
        ),
        (
            "conversations".to_owned(),
            json!({ "contact_id": theirs.contact.id }),
            "contact_id",
        ),
        (
            format!("conversations/{}/replies", conversation.id),
            json!({ "message_template_id": theirs.template.id, "body_params": ["Asha"] }),
            "message_template_id",
        ),
        (
            "campaigns".to_owned(),
            json!({
                "title": "Diwali",
                "message_template_id": theirs.template.id,
                "body_params": ["{name}"],
                "contact_list_ids": [list.id],
            }),
            "message_template_id",
        ),
        (
            "campaigns".to_owned(),
            json!({
                "title": "Diwali",
                "message_template_id": template.id,
                "body_params": ["{name}"],
                "contact_list_ids": [theirs.list.id],
            }),
            "contact_list_ids.0",
        ),
        (
            "campaigns".to_owned(),
            json!({
                "title": "Diwali",
                "message_template_id": template.id,
                "body_params": ["{name}"],
                "smart_segment_ids": [theirs.segment.id],
            }),
            "smart_segment_ids.0",
        ),
        (
            "campaigns".to_owned(),
            json!({
                "title": "Diwali",
                "message_template_id": template.id,
                "body_params": ["{name}"],
                "contact_list_ids": [list.id],
                "included_tag_ids": [theirs.tag.id],
            }),
            "included_tag_ids.0",
        ),
        (
            "campaigns".to_owned(),
            json!({
                "title": "Diwali",
                "message_template_id": template.id,
                "body_params": ["{name}"],
                "contact_list_ids": [list.id],
                "excluded_tag_ids": [theirs.tag.id],
            }),
            "excluded_tag_ids.0",
        ),
        (
            "campaigns".to_owned(),
            json!({
                "title": "Diwali",
                "message_template_id": template.id,
                "body_params": ["{name}"],
                "contact_list_ids": [list.id],
                "read_tag_id": theirs.tag.id,
            }),
            "read_tag_id",
        ),
    ] {
        app.post(format!("/{}/{uri}", company.slug))
            .acting_as(&user)
            .json(input)
            .await
            .assert_invalid(&[error]);
    }

    theirs.list.contacts().attach(&theirs.contact).await?;
    app.post(format!("/{}/campaigns/audience", company.slug))
        .acting_as(&user)
        .json(json!({ "contact_list_ids": [theirs.list.id], "smart_segment_ids": [theirs.segment.id] }))
        .await
        .assert_json(json!({ "count": 0 }));

    app.post(format!("/{}/contact-imports", company.slug))
        .acting_as(&user)
        .attach(
            "file",
            Attachment::from_data(b"Asha,919812345678\n".to_vec(), "contacts.csv"),
        )
        .from(&format!("/{}/contact-imports", company.slug))
        .form([("contact_list_id", theirs.list.id.to_string().as_str())])
        .await
        .assert_redirect_back_with_errors(&["contact_list_id"]);

    app.put(format!("/{}/conversations/{}", company.slug, conversation.id))
        .acting_as(&user)
        .json(json!({ "status": "open", "assigned_user_id": outsider.id }))
        .await
        .assert_invalid(&["assigned_user_id"]);

    Ok(())
}

#[laravel::test]
async fn names_only_have_to_be_unique_within_a_company(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Owner).create().await?;
    let theirs = Records::create().await?;

    for _ in 0..2 {
        app.post(format!("/{}/tags", company.slug))
            .acting_as(&user)
            .json(json!({ "name": theirs.tag.name, "color": "sky" }))
            .await;
        app.post(format!("/{}/contact-lists", company.slug))
            .acting_as(&user)
            .json(json!({ "name": theirs.list.name }))
            .await;
    }

    app.assert_database_count("tags", 2).await;
    app.assert_database_count("contact_lists", 2).await;

    Ok(())
}

#[laravel::test]
async fn agents_work_with_contacts_and_chats_but_cannot_manage_the_company(app: Application) -> laravel::Result<()> {
    let Records {
        company,
        contact,
        list,
        tag,
        template,
        campaign,
        auto_reply,
        conversation,
        segment,
        import,
    } = Records::create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;

    for uri in [
        "contacts".to_owned(),
        format!("contacts/{}/edit", contact.id),
        "contact-lists".to_owned(),
        "smart-segments".to_owned(),
        "tags".to_owned(),
        "message-templates".to_owned(),
        format!("campaigns/{}", campaign.id),
        "auto-replies".to_owned(),
        format!("conversations/{}", conversation.id),
    ] {
        app.get(format!("/{}/{uri}", company.slug))
            .acting_as(&agent)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("company.can_manage", false);
    }

    for (method, uri) in [
        (Method::GET, "contacts/export".to_owned()),
        (Method::GET, "contact-imports".to_owned()),
        (Method::POST, "contact-imports".to_owned()),
        (Method::GET, format!("contact-imports/{}/edit", import.id)),
        (Method::PUT, format!("contact-imports/{}", import.id)),
        (Method::POST, "smart-segments/preview".to_owned()),
        (Method::POST, "smart-segments".to_owned()),
        (Method::PUT, format!("smart-segments/{}", segment.id)),
        (Method::DELETE, format!("smart-segments/{}", segment.id)),
        (Method::DELETE, format!("contacts/{}", contact.id)),
        (Method::POST, "contact-lists".to_owned()),
        (Method::PUT, format!("contact-lists/{}", list.id)),
        (Method::DELETE, format!("contact-lists/{}", list.id)),
        (Method::POST, "tags".to_owned()),
        (Method::PUT, format!("tags/{}", tag.id)),
        (Method::DELETE, format!("tags/{}", tag.id)),
        (Method::POST, "message-templates/sync".to_owned()),
        (Method::GET, "message-templates/create".to_owned()),
        (Method::POST, "message-templates".to_owned()),
        (Method::GET, format!("message-templates/{}/edit", template.id)),
        (Method::PUT, format!("message-templates/{}", template.id)),
        (Method::DELETE, format!("message-templates/{}", template.id)),
        (Method::POST, format!("message-templates/{}/submission", template.id)),
        (Method::GET, "campaigns/create".to_owned()),
        (Method::POST, "campaigns".to_owned()),
        (Method::DELETE, format!("campaigns/{}", campaign.id)),
        (Method::POST, format!("campaigns/{}/launch", campaign.id)),
        (Method::POST, "campaigns/audience".to_owned()),
        (Method::GET, format!("campaigns/{}/edit", campaign.id)),
        (Method::PUT, format!("campaigns/{}", campaign.id)),
        (Method::DELETE, format!("campaigns/{}/schedule", campaign.id)),
        (Method::GET, format!("campaigns/{}/export", campaign.id)),
        (Method::GET, "company-settings/edit".to_owned()),
        (Method::PUT, "company-settings".to_owned()),
        (Method::GET, "auto-replies/create".to_owned()),
        (Method::POST, "auto-replies".to_owned()),
        (Method::GET, format!("auto-replies/{}/edit", auto_reply.id)),
        (Method::PUT, format!("auto-replies/{}", auto_reply.id)),
        (Method::DELETE, format!("auto-replies/{}", auto_reply.id)),
    ] {
        let uri = format!("/{}/{uri}", company.slug);
        let request = match method {
            Method::GET => app.get(&uri),
            Method::PUT => app.put(&uri).json(json!({})),
            Method::POST => app.post(&uri).json(json!({})),
            _ => app.delete(&uri),
        };
        let status = request.acting_as(&agent).await.status();

        assert_eq!(status, 403, "{method} {uri}");
    }

    let bulk_actions = format!("/{}/contacts/bulk-actions", company.slug);
    for (action, status) in [("unsubscribe", 302), ("delete", 403)] {
        app.post(&bulk_actions)
            .acting_as(&agent)
            .json(json!({ "action": action, "contact_ids": [contact.id] }))
            .await
            .assert_status(status);
    }
    app.assert_model_exists(&contact).await;

    Ok(())
}

#[laravel::test]
async fn the_switcher_lists_only_the_users_active_companies(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let suspended = Company::factory().suspended().create().await?;
    Company::factory().create().await?;
    let user = User::factory()
        .member_of(&suspended, Role::Owner)
        .member_of(&company, Role::Admin)
        .create()
        .await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_redirect_to(format!("/{}", company.slug));
    app.get(format!("/{}", company.slug))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("company.can_manage", true)
        .equals("companies", json!([{ "name": company.name, "slug": company.slug }]));

    Ok(())
}

#[laravel::test]
async fn a_company_cannot_take_an_address_the_app_uses(app: Application) -> laravel::Result<()> {
    app.command(r#"users:create "Asha" asha@example.com "Login""#).await;

    app.assert_database_count("companies", 0).await;
    app.assert_database_count("users", 0).await;

    Ok(())
}

/// One of everything a company can own.
struct Records {
    company: Company,
    contact: Contact,
    list: ContactList,
    tag: Tag,
    template: MessageTemplate,
    campaign: Campaign,
    auto_reply: AutoReply,
    conversation: Conversation,
    segment: SmartSegment,
    import: ContactImport,
}

impl Records {
    async fn create() -> laravel::Result<Records> {
        let company = Company::factory().create().await?;
        let contact = Contact::factory().recycle(&company).create().await?;
        let template = MessageTemplate::factory().approved().recycle(&company).create().await?;

        for (direction, status) in [
            (Direction::Outbound, MessageStatus::Read),
            (Direction::Outbound, MessageStatus::Failed),
            (Direction::Inbound, MessageStatus::Received),
        ] {
            create!(Message {
                company: &company,
                contact: &contact,
                direction,
                body: "Hello",
                status,
            })
            .await?;
        }

        Ok(Records {
            list: ContactList::factory().recycle(&company).create().await?,
            tag: Tag::factory().recycle(&company).create().await?,
            segment: create!(SmartSegment {
                company: &company,
                name: "VIPs",
                filters: Json(Vec::new())
            })
            .await?,
            import: create!(ContactImport {
                company: &company,
                tag_ids: Json(Vec::new()),
                subscribed: true,
                path: "contact-imports/theirs.csv",
                columns: Json(Vec::new()),
                mapping: Json(Vec::new()),
                total: 1,
            })
            .await?,
            campaign: Campaign::factory()
                .recycle(&company)
                .recycle(&template)
                .create()
                .await?,
            auto_reply: AutoReply::factory().recycle(&company).create().await?,
            conversation: create!(Conversation::factory() { unread: true, contact: &contact })
                .recycle(&company)
                .await?,
            company,
            contact,
            template,
        })
    }
}

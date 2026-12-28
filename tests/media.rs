use app::jobs::{DownloadMedia, SendMessage};
use app::models::{
    Company, Contact, Conversation, Direction, MediaFile, MediaKind, Message, MessageContent, MessageStatus,
    MessageTemplate, ReceivedContent, Role, TemplateValues, User, WhatsAppAccount,
};
use laravel::db::Json;
use laravel::http::client::{self, Attachment};
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

const PDF: &[u8] = b"%PDF-1.7\n<script>alert(1)</script>";

#[laravel::test]
async fn uploads_are_kept_under_the_company_with_their_real_type(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let disk = storage::fake("local")?;

    app.post(format!("/{}/media-files", company.slug))
        .acting_as(&user)
        .attach(
            "file",
            Attachment::from_data(PDF, "../../prices.html").mime("text/html"),
        )
        .await
        .assert_status(201);

    let file = MediaFile::query().first_or_fail().await?;
    assert_eq!(file.company_id, company.id);
    assert_eq!(file.user_id, Some(user.id));
    assert_eq!(file.kind, MediaKind::Document);
    assert_eq!(file.mime_type, "application/pdf");
    assert_eq!(file.name, "prices.html.pdf");
    assert!(file.path.starts_with(&format!("media/{}/", company.id)));
    disk.assert_exists(&file.path).await;

    Ok(())
}

#[laravel::test]
async fn files_whatsapp_would_refuse_are_refused(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let _disk = storage::fake("local")?;
    let mut large_png = b"\x89PNG\r\n\x1a\n".to_vec();
    large_png.resize(5 * 1024 * 1024 + 1, 0);

    for file in [
        Attachment::from_data("<html><script>alert(1)</script></html>", "photo.png").mime("image/png"),
        Attachment::from_data("<svg xmlns=\"http://www.w3.org/2000/svg\"/>", "logo.svg"),
        Attachment::from_data(b"GIF89a\x01\x00\x01\x00".as_slice(), "cat.gif"),
        Attachment::from_data(b"MZ\x90\x00".as_slice(), "setup.txt"),
        Attachment::from_data(b"OggS\x00\x00 vorbis".as_slice(), "song.ogg"),
        Attachment::from_data(
            b"RIFF\x00\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x02\x00\x00\x00".as_slice(),
            "wave.webp",
        ),
        Attachment::from_data(large_png, "huge.png"),
    ] {
        app.post(format!("/{}/media-files", company.slug))
            .acting_as(&user)
            .header("accept", "application/json")
            .attach("file", file)
            .await
            .assert_invalid(&["file"]);
    }
    app.assert_database_count("media_files", 0).await;

    Ok(())
}

#[laravel::test]
async fn only_members_of_the_company_can_open_its_files(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let other = Company::factory().create().await?;
    let member = User::factory().member_of(&company, Role::Agent).create().await?;
    let stranger = User::factory().member_of(&other, Role::Owner).create().await?;
    let _disk = storage::fake("local")?;
    storage::put("media/photo.png", "pixels").await?;
    let file = MediaFile::factory().recycle(&company).create().await?;
    let url = format!("/{}/media-files/{}", company.slug, file.id);

    app.get(&url).await.assert_redirect_to("/login");
    app.get(&url).acting_as(&stranger).await.assert_not_found();
    app.get(format!("/{}/media-files/{}", other.slug, file.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.get(&url).acting_as(&member).await.assert_ok().assert_see("pixels");

    Ok(())
}

#[laravel::test]
async fn an_uploaded_file_cannot_run_as_a_page(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let _disk = storage::fake("local")?;
    storage::put("media/photo.png", "pixels").await?;
    storage::put("media/price-list.pdf", PDF).await?;
    storage::put("media/page.bin", "<script>alert(1)</script>").await?;
    let photo = MediaFile::factory().recycle(&company).create().await?;
    let document = MediaFile::factory().document().recycle(&company).create().await?;
    let unknown = create!(MediaFile::factory().document() {
        name: "page.html",
        mime_type: "application/octet-stream",
        path: "media/page.bin",
    })
    .recycle(&company)
    .await?;

    for (file, disposition) in [(&photo, "inline"), (&document, "attachment"), (&unknown, "attachment")] {
        let response = app
            .get(format!("/{}/media-files/{}", company.slug, file.id))
            .acting_as(&user)
            .await;

        response
            .assert_ok()
            .assert_header("content-type", file.mime_type.as_str())
            .assert_header("x-content-type-options", "nosniff")
            .assert_header("content-security-policy", "sandbox; default-src 'none'");
        let sent = response.header("content-disposition").unwrap_or_default().to_owned();
        assert!(sent.starts_with(disposition), "{sent}");
    }

    Ok(())
}

async fn connected_company() -> laravel::Result<Company> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company, phone_number_id: "1001", business_account_id: "2002" })
        .await?;

    Ok(company)
}

async fn received_photo(company: &Company) -> laravel::Result<Message> {
    let received = ReceivedContent::Media {
        kind: MediaKind::Image,
        wa_media_id: "555".into(),
        mime_type: "image/jpeg".into(),
        name: None,
        caption: Some("Is this in stock?".into()),
        media_id: None,
        failed: false,
    };

    create!(Message {
        company: company,
        contact: Contact::factory().recycle(company),
        direction: Direction::Inbound,
        body: received.summary(),
        received: received,
        status: MessageStatus::Received,
    })
    .await
}

fn media_of(message: &Message) -> (Option<i64>, bool) {
    match &message.received {
        Some(ReceivedContent::Media { media_id, failed, .. }) => (*media_id, *failed),
        other => panic!("not media: {other:?}"),
    }
}

#[laravel::test]
async fn incoming_media_is_downloaded_from_meta(app: Application) -> laravel::Result<()> {
    let company = connected_company().await?;
    let disk = storage::fake("local")?;
    let http = client::fake()
        .with(
            "graph.facebook.com/*/555?phone_number_id=1001",
            json!({ "url": "https://lookaside.example.com/555", "mime_type": "image/jpeg", "file_size": "6" }),
        )
        .with("lookaside.example.com/555", "pixels")
        .prevent_stray_requests();
    let message = received_photo(&company).await?;

    app.job(DownloadMedia {
        message: message.clone(),
    })
    .await
    .assert_succeeded();

    http.assert_sent(|request| {
        request.url().contains("lookaside") && request.has_header("authorization", "Bearer test-token")
    });
    let file = MediaFile::query().first_or_fail().await?;
    assert_eq!(file.company_id, company.id);
    assert_eq!((file.kind, file.size), (MediaKind::Image, 6));
    disk.assert_contents(&file.path, "pixels").await;
    let message = Message::find_or_fail(message.id).await?;
    assert_eq!(media_of(&message), (Some(file.id), false));

    app.job(DownloadMedia { message }).await.assert_succeeded();
    app.assert_database_count("media_files", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_download_that_fails_is_tried_again_and_too_large_files_are_not_kept(
    app: Application,
) -> laravel::Result<()> {
    let company = connected_company().await?;
    let _disk = storage::fake("local")?;
    let _http = client::fake().with(
        "graph.facebook.com/*",
        client::sequence()
            .push(503)
            .push(json!({ "url": "https://lookaside.example.com/555", "file_size": 200_000_000 })),
    );
    let message = received_photo(&company).await?;

    for _ in 0..2 {
        app.job(DownloadMedia {
            message: message.clone(),
        })
        .await
        .assert_failed();
    }
    app.assert_database_count("media_files", 0).await;

    Ok(())
}

async fn outgoing(company: &Company, content: MessageContent) -> laravel::Result<Message> {
    create!(Message {
        company: company,
        contact: Contact::factory().recycle(company),
        direction: Direction::Outbound,
        body: content.summary(),
        content: content,
        status: MessageStatus::Queued,
    })
    .await
}

#[laravel::test]
async fn a_file_is_uploaded_once_and_then_reused(app: Application) -> laravel::Result<()> {
    let company = connected_company().await?;
    let _disk = storage::fake("local")?;
    storage::put("media/price-list.pdf", PDF).await?;
    let http = client::fake()
        .with("graph.facebook.com/*/1001/media", json!({ "id": "777" }))
        .with(
            "graph.facebook.com/*/1001/messages",
            client::sequence()
                .push(json!({ "messages": [{ "id": "wamid.1" }] }))
                .push(json!({ "messages": [{ "id": "wamid.2" }] })),
        )
        .prevent_stray_requests();
    let file = MediaFile::factory().document().recycle(&company).create().await?;

    for _ in 0..2 {
        let message = outgoing(
            &company,
            MessageContent::Document {
                media_id: file.id,
                caption: Some("Our prices".into()),
            },
        )
        .await?;
        app.job(SendMessage {
            message: message.clone(),
        })
        .await
        .assert_succeeded();
        assert_eq!(Message::find_or_fail(message.id).await?.status, MessageStatus::Sent);
    }

    http.assert_sent_count(3);
    http.assert_sent(|request| {
        request.has_file("file", "price-list.pdf") && request.data()["type"] == "application/pdf"
    });
    http.assert_sent(|request| {
        request.data()["document"] == json!({ "id": "777", "caption": "Our prices", "filename": "price-list.pdf" })
    });

    Ok(())
}

#[laravel::test]
async fn each_type_of_content_is_sent_in_metas_format(app: Application) -> laravel::Result<()> {
    let company = connected_company().await?;
    let cases = [
        (
            json!({ "type": "buttons", "header": "Order", "body": "Confirm?", "footer": "Thanks", "buttons": [{ "id": "yes", "title": "Yes" }] }),
            json!({
                "type": "button",
                "header": { "type": "text", "text": "Order" },
                "body": { "text": "Confirm?" },
                "footer": { "text": "Thanks" },
                "action": { "buttons": [{ "type": "reply", "reply": { "id": "yes", "title": "Yes" } }] },
            }),
        ),
        (
            json!({ "type": "list", "body": "Pick a slot", "button": "Slots", "sections": [
                { "title": "Morning", "rows": [{ "id": "9", "title": "9 am", "description": "First" }, { "id": "10", "title": "10 am" }] },
            ] }),
            json!({
                "type": "list",
                "body": { "text": "Pick a slot" },
                "action": { "button": "Slots", "sections": [
                    { "title": "Morning", "rows": [{ "id": "9", "title": "9 am", "description": "First" }, { "id": "10", "title": "10 am" }] },
                ] },
            }),
        ),
        (
            json!({ "type": "url_button", "body": "See it", "button": "Open", "url": "https://example.com" }),
            json!({
                "type": "cta_url",
                "body": { "text": "See it" },
                "action": { "name": "cta_url", "parameters": { "display_text": "Open", "url": "https://example.com" } },
            }),
        ),
        (
            json!({ "type": "location_request", "body": "Where are you?" }),
            json!({
                "type": "location_request_message",
                "body": { "text": "Where are you?" },
                "action": { "name": "send_location" },
            }),
        ),
    ];

    for (index, (content, expected)) in cases.into_iter().enumerate() {
        let http = client::fake().with("*", json!({ "messages": [{ "id": format!("wamid.{index}") }] }));
        let content: MessageContent = serde_json::from_value(content)?;
        content.validate(company.id, "content").await?;
        let message = outgoing(&company, content).await?;

        app.job(SendMessage { message }).await.assert_succeeded();

        http.assert_sent(|request| {
            request.data()["type"] == "interactive" && request.data()["interactive"] == expected
        });
    }

    Ok(())
}

#[laravel::test]
async fn a_template_is_sent_with_its_file_and_button_values(app: Application) -> laravel::Result<()> {
    let company = connected_company().await?;
    let _disk = storage::fake("local")?;
    storage::put("media/photo.png", "pixels").await?;
    let http = client::fake()
        .with("graph.facebook.com/*/1001/media", json!({ "id": "777" }))
        .with(
            "graph.facebook.com/*/1001/messages",
            json!({ "messages": [{ "id": "wamid.1" }] }),
        )
        .prevent_stray_requests();
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let conversation = Conversation::factory().expired().recycle(&company).create().await?;
    let file = MediaFile::factory().recycle(&company).create().await?;
    let buttons = serde_json::from_value(json!([
        { "kind": "quick_reply", "text": "No" },
        { "kind": "url", "text": "Shop", "value": "https://example.com/{{1}}", "example": "x" },
        { "kind": "copy_code", "text": "Copy code", "value": "SAMPLE" },
    ]))?;
    let template = create!(MessageTemplate::factory().approved() {
        header_media_kind: MediaKind::Image,
        buttons: Json(buttons),
    })
    .recycle(&company)
    .await?;
    let url = format!("/{}/conversations/{}/replies", company.slug, conversation.id);
    let theirs = MediaFile::factory().create().await?;

    for (header, params, field) in [
        (json!(null), json!(["summer sale", "SAVE10"]), "header_media_id"),
        (json!(theirs.id), json!(["summer sale", "SAVE10"]), "header_media_id"),
        (json!(file.id), json!(["summer sale"]), "button_params"),
    ] {
        app.post(&url)
            .acting_as(&user)
            .json(json!({
                "message_template_id": template.id, "body_params": ["Asha"],
                "header_media_id": header, "button_params": params,
            }))
            .await
            .assert_invalid(&[field]);
    }

    app.post(&url)
        .acting_as(&user)
        .json(json!({
            "message_template_id": template.id, "body_params": ["Asha"],
            "header_media_id": file.id, "button_params": ["summer sale", "SAVE10"],
        }))
        .await
        .assert_valid(&[]);

    http.assert_sent(|request| {
        request.data()["template"]["components"]
            == json!([
                { "type": "header", "parameters": [{ "type": "image", "image": { "id": "777" } }] },
                { "type": "body", "parameters": [{ "type": "text", "text": "Asha" }] },
                { "type": "button", "sub_type": "url", "index": "1", "parameters": [{ "type": "text", "text": "summer%20sale" }] },
                { "type": "button", "sub_type": "copy_code", "index": "2", "parameters": [{ "type": "coupon_code", "coupon_code": "SAVE10" }] },
            ])
    });

    Ok(())
}

#[laravel::test]
async fn a_broadcast_sends_the_templates_file_and_values(app: Application) -> laravel::Result<()> {
    let company = connected_company().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let _queue = laravel::queue::fake();
    let sample = MediaFile::factory().recycle(&company).create().await?;
    let chosen = MediaFile::factory().recycle(&company).create().await?;
    let buttons = serde_json::from_value(json!([{ "kind": "copy_code", "text": "Copy code", "value": "SAMPLE" }]))?;
    let template = create!(MessageTemplate::factory().approved() {
        header_media_kind: MediaKind::Image,
        header_media_id: sample.id,
        buttons: Json(buttons),
    })
    .recycle(&company)
    .await?;
    let list = app::models::ContactList::factory().recycle(&company).create().await?;
    let contact = Contact::factory().recycle(&company).create().await?;
    list.contacts().attach_missing(&contact).await?;

    let form = json!({
        "title": "Sale", "message_template_id": template.id, "body_params": ["{name}"],
        "header_media_id": chosen.id, "contact_list_ids": [list.id],
    });
    app.post(format!("/{}/campaigns", company.slug))
        .acting_as(&user)
        .json(&form)
        .await
        .assert_invalid(&["button_params"]);
    let mut form = form;
    form["button_params"] = json!(["{phone}"]);
    app.post(format!("/{}/campaigns", company.slug))
        .acting_as(&user)
        .json(&form)
        .await
        .assert_valid(&[]);
    let campaign = app::models::Campaign::query().first_or_fail().await?;
    app::actions::campaigns::launch(&campaign, Some(&user)).await?;

    let message = Message::query().first_or_fail().await?;
    assert_eq!(message.template_header_media_id, Some(chosen.id));
    assert_eq!(*message.template_button_params, [contact.phone.unwrap()]);

    Ok(())
}

#[laravel::test]
async fn members_reply_with_any_content_and_get_errors_by_field(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let _queue = laravel::queue::fake();
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let conversation = Conversation::factory().recycle(&company).create().await?;
    let expired = Conversation::factory().expired().recycle(&company).create().await?;
    let mine = MediaFile::factory().recycle(&company).create().await?;
    let theirs = MediaFile::factory().create().await?;
    let url = format!("/{}/conversations/{}/replies", company.slug, conversation.id);
    let rows = |count: usize| {
        (0..count)
            .map(|index| json!({ "title": format!("Option {index}") }))
            .collect::<Vec<_>>()
    };
    let long = "x".repeat(1025);

    for (content, field) in [
        (json!({ "type": "image", "media_id": theirs.id }), "content.media_id"),
        (json!({ "type": "video", "media_id": mine.id }), "content.media_id"),
        (
            json!({ "type": "image", "media_id": mine.id, "caption": long }),
            "content.caption",
        ),
        (
            json!({ "type": "buttons", "body": "Hi", "buttons": [] }),
            "content.buttons",
        ),
        (
            json!({ "type": "buttons", "body": "Hi", "buttons": [{ "title": "Yes" }, { "title": "yes" }] }),
            "content.buttons",
        ),
        (
            json!({ "type": "buttons", "body": "Hi", "buttons": [{ "title": "This title is far too long" }] }),
            "content.buttons.0.title",
        ),
        (
            json!({ "type": "list", "body": "Hi", "button": "Open", "sections": [{ "rows": rows(11) }] }),
            "content.sections",
        ),
        (
            json!({ "type": "url_button", "body": "Hi", "button": "Open", "url": "javascript:alert(1)" }),
            "content.url",
        ),
    ] {
        app.post(&url)
            .acting_as(&user)
            .json(json!({ "content": content }))
            .await
            .assert_invalid(&[field]);
    }
    app.post(format!("/{}/conversations/{}/replies", company.slug, expired.id))
        .acting_as(&user)
        .json(json!({ "content": { "type": "image", "media_id": mine.id } }))
        .await
        .assert_invalid(&["body"]);
    app.assert_database_count("messages", 0).await;

    app.post(&url)
        .acting_as(&user)
        .json(json!({ "content": { "type": "image", "media_id": mine.id, "caption": " Here it is " } }))
        .await
        .assert_valid(&[]);
    app.post(&url)
        .acting_as(&user)
        .json(json!({ "content": { "type": "buttons", "body": "Confirm?", "buttons": [{ "title": "Yes" }, { "id": "button-1", "title": "No" }] } }))
        .await
        .assert_valid(&[]);

    let messages = Message::query().order_by(Message::id).get().await?;
    assert_eq!(messages[0].body, "Photo: Here it is");
    assert_eq!(messages[1].body, "Confirm?");
    let Some(MessageContent::Buttons { buttons, .. }) = &messages[1].content else {
        panic!("the buttons were kept");
    };
    assert_eq!([&buttons[0].id, &buttons[1].id], ["button-2", "button-1"]);

    app.get(format!("/{}/conversations/{}", company.slug, conversation.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("media", 1);

    Ok(())
}

#[laravel::test]
async fn template_values_can_be_only_the_body(_app: Application) {
    let values = TemplateValues::from(vec!["Asha".to_owned()]);

    assert_eq!(values.body_params, ["Asha"]);
    assert!(values.button_params.is_empty());
}

use laravel::auth::{Access, policy};
use laravel::db::{self, Condition, col};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{ChatAccess, Company, Conversation, User};

const MEGABYTE: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Image,
    Video,
    Audio,
    Document,
    Sticker,
}

impl MediaKind {
    /// The largest file of this kind that WhatsApp sends.
    pub fn max_bytes(self) -> u64 {
        match self {
            MediaKind::Image => 5 * MEGABYTE,
            MediaKind::Video | MediaKind::Audio => 16 * MEGABYTE,
            MediaKind::Document => 100 * MEGABYTE,
            MediaKind::Sticker => MEGABYTE / 2,
        }
    }

    /// The name Meta gives this kind in message payloads.
    pub fn as_str(self) -> &'static str {
        match self {
            MediaKind::Image => "image",
            MediaKind::Video => "video",
            MediaKind::Audio => "audio",
            MediaKind::Document => "document",
            MediaKind::Sticker => "sticker",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MediaKind::Image => "Photo",
            MediaKind::Video => "Video",
            MediaKind::Audio => "Audio",
            MediaKind::Document => "Document",
            MediaKind::Sticker => "Sticker",
        }
    }
}

/// A private file that belongs to one company: something a member uploaded or a contact sent.
#[model]
pub struct MediaFile {
    pub id: i64,
    pub company_id: i64,
    /// The member who uploaded it, or `None` for files that contacts sent.
    pub user_id: Option<u64>,
    pub kind: MediaKind,
    pub name: String,
    pub mime_type: String,
    pub size: i64,
    #[serde(skip)]
    pub path: String,
    /// Meta's copy of the file, which only the phone number it was uploaded to can send.
    #[serde(skip)]
    pub wa_media_id: Option<String>,
    #[serde(skip)]
    pub wa_phone_number_id: Option<String>,
    #[serde(skip)]
    pub wa_uploaded_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
}

pub struct MediaFilePolicy;

#[policy]
impl MediaFilePolicy {
    /// Members see the files of the chats they may see, what they uploaded, and what the company sends to everyone.
    pub async fn view(user: &User, file: &MediaFile) -> laravel::Result<Access> {
        let may_view = match user.chat_access_in(file.company_id).await? {
            None => false,
            Some(ChatAccess::All) => true,
            Some(access) => {
                file.user_id == Some(user.id)
                    || file.is_shared().await?
                    || file.is_in_chats(Conversation::visible_with(access, user.id)).await?
            }
        };

        Ok(if may_view {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        })
    }
}

impl MediaFile {
    /// Whether a template, broadcast, quick reply, auto-reply, automation or sequence uses it, which every member can open.
    async fn is_shared(&self) -> laravel::Result<bool> {
        for (table, column) in [
            ("quick_replies", "content->media_id"),
            ("message_templates", "header_media_id"),
            ("campaigns", "header_media_id"),
            ("auto_replies", "content->media_id"),
            ("auto_replies", "template_values->header_media_id"),
            ("automations", "content->media_id"),
        ] {
            let is_used = db::table(table)
                .filter(col("company_id").eq(self.company_id) & col(column).eq(self.id))
                .exists()
                .await?;
            if is_used {
                return Ok(true);
            }
        }

        db::table("sequence_steps")
            .join("sequences", col("sequences.id").eq(col("sequence_steps.sequence_id")))
            .filter(col("sequences.company_id").eq(self.company_id))
            .filter(col("sequence_steps.template_values->header_media_id").eq(self.id))
            .exists()
            .await
    }

    async fn is_in_chats(&self, visible: Condition) -> laravel::Result<bool> {
        let contacts = Conversation::query()
            .filter(Conversation::company_id.eq(self.company_id))
            .filter(visible)
            .select_column(Conversation::contact_id);
        let is_file = col("content->media_id").eq(self.id)
            | col("received->media_id").eq(self.id)
            | col("template_header_media_id").eq(self.id);

        db::table("messages")
            .filter(col("company_id").eq(self.company_id) & is_file)
            .filter(col("contact_id").is_in(contacts))
            .exists()
            .await
    }
}

#[factory(MediaFile)]
pub struct MediaFileFactory;

impl MediaFileFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<MediaFile> {
        create!(MediaFile {
            company: Company::factory(),
            kind: MediaKind::Image,
            name: "photo.png",
            mime_type: "image/png",
            size: 68,
            path: "media/photo.png",
        })
    }

    pub fn document(self) -> Self {
        self.state(|file, _| {
            file.kind(MediaKind::Document)
                .name("price-list.pdf")
                .mime_type("application/pdf")
                .path("media/price-list.pdf")
        })
    }
}

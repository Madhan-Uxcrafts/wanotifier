use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Company;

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

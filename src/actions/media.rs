use std::path::Path;

use laravel::cache;
use laravel::http::UploadedFile;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;
use laravel::str;
use laravel::stream::{StreamExt, TryStreamExt};
use tokio::io::AsyncReadExt;

use crate::models::{MediaFile, MediaKind, WhatsAppAccount};
use crate::services::whatsapp::{self, UploadedMedia};

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("{0}")]
    Unacceptable(String),
    #[error("The file that this message sends no longer exists.")]
    Missing,
    #[error("The file is larger than WhatsApp allows.")]
    TooLarge,
}

/// A file type that WhatsApp sends.
struct FileType {
    mime: &'static str,
    extension: &'static str,
    kind: MediaKind,
}

const fn file_type(mime: &'static str, extension: &'static str, kind: MediaKind) -> FileType {
    FileType { mime, extension, kind }
}

const FILE_TYPES: [FileType; 18] = [
    file_type("image/jpeg", "jpg", MediaKind::Image),
    file_type("image/png", "png", MediaKind::Image),
    file_type("image/webp", "webp", MediaKind::Image),
    file_type("video/mp4", "mp4", MediaKind::Video),
    file_type("video/3gpp", "3gp", MediaKind::Video),
    file_type("audio/aac", "aac", MediaKind::Audio),
    file_type("audio/amr", "amr", MediaKind::Audio),
    file_type("audio/mpeg", "mp3", MediaKind::Audio),
    file_type("audio/mp4", "m4a", MediaKind::Audio),
    file_type("audio/ogg", "ogg", MediaKind::Audio),
    file_type("application/pdf", "pdf", MediaKind::Document),
    file_type("text/plain", "txt", MediaKind::Document),
    file_type("application/msword", "doc", MediaKind::Document),
    file_type(
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "docx",
        MediaKind::Document,
    ),
    file_type("application/vnd.ms-excel", "xls", MediaKind::Document),
    file_type(
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xlsx",
        MediaKind::Document,
    ),
    file_type("application/vnd.ms-powerpoint", "ppt", MediaKind::Document),
    file_type(
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "pptx",
        MediaKind::Document,
    ),
];

const UNKNOWN_TYPE: &str = "application/octet-stream";
const OPUS_HEADER: &[u8] = b"OpusHead";

/// The type of a file whose own type isn't one that WhatsApp sends, which browsers only ever download.
fn known_type(mime: &str) -> Option<&'static FileType> {
    FILE_TYPES.iter().find(|file_type| file_type.mime == mime)
}

/// Keeps a member's upload after checking what it really is, whatever its name and the browser say. Fails with
/// `MediaError::Unacceptable` when WhatsApp wouldn't send it.
pub async fn store_upload(company_id: i64, user_id: u64, file: &UploadedFile) -> laravel::Result<MediaFile> {
    let start = start_of(file.path()).await?;
    let file_type = detect(file, &start)?;

    if file.size() > file_type.kind.max_bytes() {
        let megabytes = file_type.kind.max_bytes() / 1024 / 1024;
        let label = file_type.kind.label();
        return Err(MediaError::Unacceptable(format!("{label} files can be up to {megabytes} MB.")).into());
    }

    let path = file
        .store_as(
            directory(company_id),
            format!("{}.{}", str::random(40), file_type.extension),
        )
        .await?;

    create!(MediaFile {
        company_id: company_id,
        user_id: user_id,
        kind: file_type.kind,
        name: display_name(file.client_name(), file_type.extension),
        mime_type: file_type.mime,
        size: i64::try_from(file.size())?,
        path: path,
    })
    .await
}

/// Keeps a file that a contact sent. Types that WhatsApp doesn't list can still arrive as documents.
pub async fn store_received(
    account: &WhatsAppAccount,
    wa_media_id: &str,
    kind: MediaKind,
    mime_type: &str,
    name: Option<&str>,
) -> laravel::Result<MediaFile> {
    let mime = mime_type.split(';').next().unwrap_or_default().trim().to_lowercase();
    let file_type = known_type(&mime).filter(|file_type| kind == MediaKind::Sticker || file_type.kind == kind);
    let extension = file_type.map_or("bin", |file_type| file_type.extension);
    let path = format!("{}/{}.{extension}", directory(account.company_id), str::random(40));

    // Meta accepts up to 100 MB from contacts, whatever the kind...
    let limit = MediaKind::Document.max_bytes();
    let mut received = 0;
    let chunks = whatsapp::download_media(account, wa_media_id, limit)
        .await?
        .chunks()
        .map_err(laravel::Error::from)
        .and_then(move |chunk| {
            received += chunk.len() as u64;
            std::future::ready(if received > limit {
                Err(MediaError::TooLarge.into())
            } else {
                Ok(chunk)
            })
        });

    if let Err(error) = storage::write_stream(&path, chunks.boxed()).await {
        storage::delete(&path).await?;
        return Err(error);
    }

    let name = match (name, file_type) {
        (Some(name), Some(file_type)) => display_name(name, file_type.extension),
        (Some(name), None) => clean_name(name),
        (None, _) => format!("{}.{extension}", kind.label().to_lowercase()),
    };

    create!(MediaFile {
        company_id: account.company_id,
        kind: kind,
        name: name,
        mime_type: file_type.map_or(UNKNOWN_TYPE, |file_type| file_type.mime),
        size: i64::try_from(storage::size(&path).await?)?,
        path: path,
    })
    .await
}

/// Meta's copy of the file, uploading it first unless the account's number already has one.
pub async fn upload_to_whatsapp(account: &WhatsAppAccount, media_id: i64) -> laravel::Result<UploadedMedia> {
    // A broadcast sends the same file many times at once, and only the first message should upload it...
    cache::lock(&format!("media.upload.{media_id}"), 3.minutes())?
        .block(2.minutes())
        .get(async || {
            let file =
                MediaFile::first_where(MediaFile::company_id.eq(account.company_id) & MediaFile::id.eq(media_id))
                    .await?;
            let mut file = file.ok_or(MediaError::Missing)?;

            if let Some(id) = current_copy(&file, account) {
                return Ok(UploadedMedia { id, name: file.name });
            }

            let id = whatsapp::upload_media(account, &file).await?;
            update!(file {
                wa_media_id: &id,
                wa_phone_number_id: &account.phone_number_id,
                wa_uploaded_at: laravel::now(),
            })
            .await?;

            Ok(UploadedMedia { id, name: file.name })
        })
        .await
}

/// Meta deletes uploads after 30 days.
fn current_copy(file: &MediaFile, account: &WhatsAppAccount) -> Option<String> {
    let is_current = file.wa_phone_number_id.as_ref() == Some(&account.phone_number_id)
        && file
            .wa_uploaded_at
            .as_ref()
            .is_some_and(|uploaded| !uploaded.plus((28 * 24).hours()).is_past());

    file.wa_media_id.clone().filter(|_| is_current)
}

fn directory(company_id: i64) -> String {
    format!("media/{company_id}")
}

async fn start_of(path: &Path) -> laravel::Result<Vec<u8>> {
    let mut start = Vec::new();
    tokio::fs::File::open(path)
        .await?
        .take(4096)
        .read_to_end(&mut start)
        .await?;

    Ok(start)
}

fn detect(file: &UploadedFile, start: &[u8]) -> Result<&'static FileType, MediaError> {
    let refuse = |reason: &str| Err(MediaError::Unacceptable(reason.to_owned()));

    let mime = match file.content_type() {
        Some("audio/m4a") => "audio/mp4",
        Some("audio/opus" | "audio/ogg") => {
            let channels = start
                .windows(OPUS_HEADER.len())
                .position(|bytes| bytes == OPUS_HEADER)
                .and_then(|position| start.get(position + OPUS_HEADER.len() + 1));
            if channels != Some(&1) {
                return refuse("WhatsApp only plays OGG audio that is recorded in mono with the Opus codec.");
            }
            "audio/ogg"
        }
        Some("image/webp") if is_animated(start) => return refuse("WhatsApp doesn't send animated WebP images."),
        Some(mime) => mime,
        None if start.get(4..11) == Some(b"ftyp3gp") => "video/3gpp",
        None if file.client_extension().is_some_and(|it| it.eq_ignore_ascii_case("txt")) && is_text(start) => {
            "text/plain"
        }
        None => "",
    };

    known_type(mime).ok_or_else(|| {
        MediaError::Unacceptable(
            "WhatsApp can't send this type of file. Use JPG, PNG, MP4, MP3, PDF, Word, Excel, PowerPoint or text."
                .into(),
        )
    })
}

/// Reads the animation flag in the header of an extended WebP file.
fn is_animated(webp: &[u8]) -> bool {
    webp.get(12..16) == Some(b"VP8X") && webp.get(20).is_some_and(|flags| flags & 0b10 != 0)
}

fn is_text(start: &[u8]) -> bool {
    let is_utf8 = match std::str::from_utf8(start) {
        Ok(_) => true,
        // The last character may have been cut in half...
        Err(error) => error.error_len().is_none(),
    };

    is_utf8 && !start.contains(&0)
}

/// The name shown to people, which always ends with the file's real extension.
fn display_name(name: &str, extension: &str) -> String {
    let name = clean_name(name);
    let has_extension = Path::new(&name)
        .extension()
        .is_some_and(|it| it.eq_ignore_ascii_case(extension) || extension == "jpg" && it.eq_ignore_ascii_case("jpeg"));

    if has_extension {
        name
    } else {
        format!("{name}.{extension}")
    }
}

fn clean_name(name: &str) -> String {
    let name: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|character| !character.is_control() && !"\"<>:|?*".contains(*character))
        .collect();
    let name = name.trim().trim_start_matches('.');
    let length = name.chars().count();
    // Cuts the front of very long names, because the end holds the extension...
    let name: String = name.chars().skip(length.saturating_sub(150)).collect();

    if name.is_empty() { "file".to_owned() } else { name }
}

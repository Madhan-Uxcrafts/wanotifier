use laravel::auth::Authenticated;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;

use crate::actions::media::{self, MediaError};
use crate::models::{Company, MediaFile, MediaFilePolicy, MediaKind, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewMediaFile {
    #[validate(required)]
    file: UploadedFile,
}

pub async fn store(
    company: Company,
    user: Authenticated<User>,
    Valid(input): Valid<NewMediaFile>,
) -> laravel::Result<(StatusCode, Json<MediaFile>)> {
    match media::store_upload(company.id, user.id, &input.file).await {
        Ok(file) => Ok((StatusCode::CREATED, Json(file))),
        Err(error) if error.is::<MediaError>() => invalid!(file => error.to_string()),
        Err(error) => Err(error),
    }
}

/// Shows photos, videos and audio in the page, and offers everything else as a download. The framework marks both so
/// that a browser never guesses another type or runs what's inside.
pub async fn show(user: Authenticated<User>, media_file: MediaFile) -> laravel::Result<Response> {
    user.authorize(MediaFilePolicy::view, &media_file).await?;

    let is_playable = ["image/", "video/", "audio/"]
        .iter()
        .any(|kind| media_file.mime_type.starts_with(kind));

    let response: FileResponse = if is_playable && media_file.kind != MediaKind::Document {
        storage::response(&media_file.path)?
    } else {
        storage::download(&media_file.path)?
    };

    Ok(response
        .name(media_file.name)
        .content_type(media_file.mime_type)
        .with_header("cache-control", "private, max-age=3600"))
}

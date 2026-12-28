use laravel::model::update;
use laravel::queue::{Queueable, job};

use crate::actions::media;
use crate::models::{Message, ReceivedContent, WhatsAppAccount};

/// Fetches a file that a contact sent. Meta keeps it for 7 days, so this keeps trying for a day.
#[derive(Queueable)]
pub struct DownloadMedia {
    pub message: Message,
}

#[job(
    name = "messages.download-media",
    tries = 8,
    backoff = [30.seconds(), 2.minutes(), 10.minutes(), 1.hours(), 4.hours(), 8.hours()],
    timeout = 10.minutes()
)]
impl DownloadMedia {
    async fn handle(self) -> laravel::Result<()> {
        let mut message = self.message;
        let Some(ReceivedContent::Media {
            kind,
            wa_media_id,
            mime_type,
            name,
            caption,
            media_id: None,
            ..
        }) = message.received.clone()
        else {
            return Ok(());
        };

        let account = WhatsAppAccount::of(message.company_id).await?;
        let file = media::store_received(&account, &wa_media_id, kind, &mime_type, name.as_deref()).await?;

        let received = ReceivedContent::Media {
            kind,
            wa_media_id,
            mime_type,
            name,
            caption,
            media_id: Some(file.id),
            failed: false,
        };
        update!(message { received }).await?;

        Ok(())
    }

    async fn failed(self, _error: &laravel::Error) -> laravel::Result<()> {
        let mut message = self.message;
        let Some(mut received) = message.received.clone() else {
            return Ok(());
        };

        if let ReceivedContent::Media { failed, .. } = &mut received {
            *failed = true;
        }
        update!(message { received }).await?;

        Ok(())
    }
}

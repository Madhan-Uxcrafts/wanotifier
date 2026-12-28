use laravel::http::Download;
use laravel::prelude::*;

use crate::actions::chatbots::transfer;
use crate::models::{Chatbot, Company};

pub async fn show(_company: Company, chatbot: Chatbot) -> laravel::Result<Download> {
    let name = chatbot.name.slug();
    let name = if name.is_empty() { "chatbot".to_owned() } else { name };

    Ok(Download::new(format!("{name}.json"), transfer::export(&chatbot).await?))
}

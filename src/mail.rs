use laravel::mail::Mailable;
use serde::{Deserialize, Serialize};

#[derive(Mailable)]
#[mail(subject = "Join {company} on {app}")]
pub struct TeamInvitation {
    pub company: String,
    pub app: String,
    pub inviter: String,
    pub url: String,
    pub days: i64,
}

/// How a broadcast went, for whoever launched it.
#[derive(Mailable)]
#[mail(subject = "How “{title}” went")]
pub struct BroadcastSummary {
    pub title: String,
    pub company: String,
    pub recipients: u64,
    pub queued: u64,
    pub sent: u64,
    pub delivered: u64,
    pub read: u64,
    pub failed: u64,
    pub url: String,
}

/// The chats that have been waiting for a member who asked to hear about them.
#[derive(Mailable)]
#[mail(subject = "Chats are waiting for an answer at {company}")]
pub struct UnreadChats {
    pub company: String,
    pub chats: Vec<UnreadChat>,
    /// How many more there are than the ones listed.
    pub more: usize,
    pub url: String,
    pub settings_url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnreadChat {
    pub name: String,
    pub messages: i64,
    pub url: String,
}

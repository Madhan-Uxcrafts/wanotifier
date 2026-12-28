use laravel::mail::Mailable;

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

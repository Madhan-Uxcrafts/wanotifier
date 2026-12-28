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

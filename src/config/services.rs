use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

/// Credentials for the WhatsApp Business Cloud API, from the Meta app's WhatsApp settings.
#[derive(Clone, Section)]
pub struct WhatsApp {
    #[env("WHATSAPP_ACCESS_TOKEN")]
    pub access_token: Option<String>,

    #[env("WHATSAPP_PHONE_NUMBER_ID")]
    pub phone_number_id: Option<String>,

    #[env("WHATSAPP_BUSINESS_ACCOUNT_ID")]
    pub business_account_id: Option<String>,

    /// The token Meta echoes back when verifying the webhook URL.
    #[env("WHATSAPP_VERIFY_TOKEN")]
    pub verify_token: Option<String>,

    /// The Meta app secret used to sign webhook payloads.
    #[env("WHATSAPP_APP_SECRET")]
    pub app_secret: Option<String>,

    #[env("WHATSAPP_GRAPH_URL", default = "https://graph.facebook.com/v21.0")]
    pub graph_url: String,
}

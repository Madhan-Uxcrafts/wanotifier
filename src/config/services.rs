use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

/// The WhatsApp Business Cloud API. Each company's own credentials live in its `WhatsAppAccount`.
#[derive(Clone, Section)]
pub struct WhatsApp {
    #[env("WHATSAPP_GRAPH_URL", default = "https://graph.facebook.com/v27.0")]
    pub graph_url: String,

    /// How fast one company's broadcasts go out. Meta allows 80 messages a second for each number by default.
    #[env("WHATSAPP_BROADCASTS_PER_SECOND", default = 10)]
    pub broadcasts_per_second: u32,
}

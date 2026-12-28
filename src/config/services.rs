use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

/// The WhatsApp Business Cloud API. Each company's own credentials live in its `WhatsAppAccount`.
#[derive(Clone, Section)]
pub struct WhatsApp {
    #[env("WHATSAPP_GRAPH_URL", default = "https://graph.facebook.com/v21.0")]
    pub graph_url: String,
}

use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Company;
use crate::services::whatsapp::WhatsAppError;

/// A company's own WhatsApp Business Cloud API number and credentials.
#[model(table = "whatsapp_accounts")]
pub struct WhatsAppAccount {
    pub id: i64,
    pub company_id: i64,
    pub phone_number_id: String,
    pub business_account_id: String,
    /// The Meta app that the token belongs to, which uploading a template's sample file needs.
    pub app_id: Option<String>,
    #[serde(skip)]
    pub access_token: Encrypted<String>,
    #[serde(skip)]
    pub app_secret: Encrypted<String>,
    /// The token Meta echoes back when verifying the company's webhook URL.
    #[default]
    pub verify_token: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
}

impl WhatsAppAccount {
    /// The account a company sends from, or an error asking them to connect one.
    pub async fn of(company_id: i64) -> laravel::Result<WhatsAppAccount> {
        let account = WhatsAppAccount::first_where(WhatsAppAccount::company_id.eq(company_id)).await?;

        Ok(account.ok_or(WhatsAppError::NotConnected)?)
    }
}

#[factory(WhatsAppAccount)]
pub struct WhatsAppAccountFactory;

impl WhatsAppAccountFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<WhatsAppAccount> {
        create!(WhatsAppAccount {
            company: Company::factory(),
            phone_number_id: fake.unique().number(100_000_000_i64..=999_999_999).to_string(),
            business_account_id: fake.unique().number(100_000_000_i64..=999_999_999).to_string(),
            access_token: "test-token",
            app_secret: "test-secret",
            verify_token: "verify-me",
        })
    }
}

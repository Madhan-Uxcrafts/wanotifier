use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Company;

/// A company's own WhatsApp Business Cloud API number and credentials.
#[model(table = "whatsapp_accounts")]
pub struct WhatsAppAccount {
    pub id: i64,
    pub company_id: i64,
    pub phone_number_id: String,
    pub business_account_id: String,
    #[serde(skip)]
    pub access_token: Encrypted<String>,
    #[serde(skip)]
    pub app_secret: Encrypted<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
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
        })
    }
}

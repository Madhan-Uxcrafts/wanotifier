use laravel::db::Json;
use laravel::model::{BelongsTo, BelongsToMany, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Company, Contact, ContactList, Message, MessageTemplate, SmartSegment};

#[model]
pub struct Campaign {
    pub id: i64,
    pub company_id: i64,
    pub title: String,
    pub message_template_id: i64,
    #[default]
    pub body_params: Json<Vec<String>>,
    pub header_media_id: Option<i64>,
    #[default]
    pub button_params: Json<Vec<String>>,
    pub launched_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub message_template: BelongsTo<MessageTemplate>,
    #[belongs_to_many]
    pub contact_lists: BelongsToMany<ContactList>,
    #[belongs_to_many]
    pub smart_segments: BelongsToMany<SmartSegment>,
    #[has_many]
    pub messages: HasMany<Message>,
}

impl Campaign {
    pub fn is_launched(&self) -> bool {
        self.launched_at.is_some()
    }

    /// Fills the template's `{{n}}` values for one contact, where `{name}` and `{phone}` stand for the contact's own details...
    pub fn params_for(&self, contact: &Contact) -> Vec<String> {
        self.body_params
            .iter()
            .map(|value| {
                value
                    .replace("{name}", &contact.name)
                    .replace("{phone}", &contact.phone)
            })
            .collect()
    }
}

#[factory(Campaign)]
pub struct CampaignFactory;

impl CampaignFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Campaign> {
        create!(Campaign {
            company: Company::factory(),
            title: fake.sentence(),
            message_template: MessageTemplate::factory().approved(),
        })
    }
}

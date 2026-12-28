use laravel::db::Condition;
use laravel::model::{BelongsTo, BelongsToMany, Faker, HasMany, HasOne, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Company, ContactList, Conversation, Message, Tag};

#[model]
pub struct Contact {
    pub id: i64,
    pub company_id: i64,
    pub name: String,
    pub phone: String,
    pub email: Option<String>,
    #[default]
    pub subscribed: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to_many]
    pub contact_lists: BelongsToMany<ContactList>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
    #[has_one]
    pub conversation: HasOne<Option<Conversation>>,
    #[has_many]
    pub messages: HasMany<Message>,
    #[has_one(latest_of_many)]
    pub latest_message: HasOne<Option<Message>>,
}

impl Contact {
    pub fn is_subscribed() -> Condition {
        Contact::subscribed.eq(true)
    }

    /// WhatsApp identifies people by their number in international format without the plus sign or separators...
    pub fn normalize_phone(phone: &str) -> String {
        phone.chars().filter(char::is_ascii_digit).collect()
    }
}

#[factory(Contact)]
pub struct ContactFactory;

impl ContactFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Contact> {
        create!(Contact {
            company: Company::factory(),
            name: fake.name(),
            phone: format!("91{}", fake.unique().number(7_000_000_000_i64..=9_999_999_999)),
        })
    }

    pub fn unsubscribed(self) -> Self {
        self.state(|contact, _| contact.subscribed(false))
    }
}

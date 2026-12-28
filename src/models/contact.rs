use std::ops::RangeInclusive;

use laravel::db::Condition;
use laravel::model::{BelongsTo, BelongsToMany, Faker, HasMany, HasOne, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Company, ContactAttribute, ContactList, Conversation, Message, Tag};

#[model]
pub struct Contact {
    pub id: i64,
    pub company_id: i64,
    /// The full name, which ends with `last_name` when there is one...
    pub name: String,
    pub last_name: Option<String>,
    pub phone: String,
    pub email: Option<String>,
    #[default]
    pub subscribed: bool,
    /// False for people who wrote in before anyone on the team added them...
    #[default]
    pub saved: bool,
    pub picture_path: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to_many]
    pub contact_lists: BelongsToMany<ContactList>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
    #[has_many]
    pub custom_attributes: HasMany<ContactAttribute>,
    #[has_one]
    pub conversation: HasOne<Option<Conversation>>,
    #[has_many]
    pub messages: HasMany<Message>,
    #[has_one(latest_of_many)]
    pub latest_message: HasOne<Option<Message>>,
}

impl Contact {
    /// How many digits an international number may have, which also fits the `phone` column...
    pub const PHONE_DIGITS: RangeInclusive<usize> = 7..=20;

    pub fn is_subscribed() -> Condition {
        Contact::subscribed.eq(true)
    }

    pub fn first_name(&self) -> &str {
        self.last_name
            .as_deref()
            .and_then(|last_name| self.name.strip_suffix(last_name))
            .map_or(self.name.as_str(), str::trim_end)
    }

    pub fn full_name(first_name: &str, last_name: Option<&str>) -> String {
        let (first_name, last_name) = (first_name.trim(), last_name.unwrap_or_default().trim());

        // Sheets often hold the full name in their only name column...
        if !last_name.is_empty() && first_name.ends_with(&format!(" {last_name}")) {
            return first_name.to_owned();
        }

        format!("{first_name} {last_name}").trim().to_owned()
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

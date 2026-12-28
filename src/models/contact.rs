use std::ops::RangeInclusive;

use laravel::db::Condition;
use laravel::model::{BelongsTo, BelongsToMany, Faker, HasMany, HasOne, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Company, ContactAttribute, ContactList, Conversation, Message, SequenceEnrollment, Tag};

#[model]
pub struct Contact {
    pub id: i64,
    pub company_id: i64,
    /// The full name, which ends with `last_name` when there is one...
    pub name: String,
    pub last_name: Option<String>,
    /// `None` for people with a username who keep their number to themselves. They have a `wa_user_id` instead.
    pub phone: Option<String>,
    /// Meta's ID for this person, such as `IN.13491208655302741918`, once it told us. See `actions::identities`.
    pub wa_user_id: Option<String>,
    pub username: Option<String>,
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
    #[has_many]
    pub sequence_enrollments: HasMany<SequenceEnrollment>,
    #[has_one(latest_of_many)]
    pub latest_message: HasOne<Option<Message>>,
}

impl Contact {
    /// How many digits an international number may have, which also fits the `phone` column...
    pub const PHONE_DIGITS: RangeInclusive<usize> = 7..=20;

    /// What `personalize` can fill in for any contact. Custom attributes come on top of these.
    pub const DETAILS: [&str; 4] = ["name", "first_name", "last_name", "phone"];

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

    /// Fills in each `{detail}` of the text with the contact's own: `name`, `first_name`, `last_name`, `phone` or a
    /// custom attribute. In `{city|your city}`, contacts without a city get the words after the bar.
    /// Load `custom_attributes` first.
    pub fn personalize(&self, text: &str) -> String {
        fill_in(text, |name| self.detail(name))
    }

    pub fn personalize_all(&self, texts: &[String]) -> Vec<String> {
        texts.iter().map(|text| self.personalize(text)).collect()
    }

    /// The first detail that the text uses without a fallback and this contact doesn't have.
    pub fn missing_detail<'a>(&self, text: &'a str) -> Option<&'a str> {
        required_details(text).find(|name| self.detail(name).is_none())
    }

    /// The first detail that the text uses without a fallback and no contact of the company has, such as a misspelt one.
    pub async fn unknown_detail(company_id: i64, text: &str) -> laravel::Result<Option<&str>> {
        let attributes = ContactAttribute::names_for(company_id).await?;

        Ok(required_details(text)
            .find(|name| !Contact::DETAILS.contains(name) && !attributes.iter().any(|attribute| attribute == name)))
    }

    fn detail(&self, name: &str) -> Option<String> {
        let value = match name {
            "name" => Some(self.name.as_str()),
            "first_name" => Some(self.first_name()),
            "last_name" => self.last_name.as_deref(),
            "phone" => self.phone.as_deref(),
            _ => self
                .custom_attributes
                .iter()
                .find(|attribute| attribute.name == name)
                .map(|attribute| attribute.value.as_str()),
        };

        // WhatsApp rejects template values with line breaks, tabs or long runs of spaces...
        value
            .map(|value| value.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|value| !value.is_empty())
    }

    /// WhatsApp identifies people by their number in international format without the plus sign or separators...
    pub fn normalize_phone(phone: &str) -> String {
        phone.chars().filter(char::is_ascii_digit).collect()
    }
}

/// Replaces each `{detail}` and `{detail|fallback}` of the text with what `detail` returns for its name.
pub(super) fn fill_in(text: &str, detail: impl Fn(&str) -> Option<String>) -> String {
    placeholders(text)
        .map(|part| match part {
            Part::Text(text) => text.to_owned(),
            Part::Detail { name, fallback } => detail(name).unwrap_or_else(|| fallback.unwrap_or_default().to_owned()),
        })
        .collect()
}

enum Part<'a> {
    Text(&'a str),
    Detail { name: &'a str, fallback: Option<&'a str> },
}

fn placeholders(mut text: &str) -> impl Iterator<Item = Part<'_>> {
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }

        if let Some((inside, rest)) = text.strip_prefix('{').and_then(|text| text.split_once('}')) {
            let (name, fallback) = match inside.split_once('|') {
                Some((name, fallback)) => (name, Some(fallback)),
                None => (inside, None),
            };
            if ContactAttribute::is_valid_name(name) {
                text = rest;
                return Some(Part::Detail { name, fallback });
            }
        }

        // Braces around anything else are ordinary text...
        let end = text
            .char_indices()
            .skip(1)
            .find(|(_, c)| *c == '{')
            .map_or(text.len(), |(at, _)| at);
        let (plain, rest) = text.split_at(end);
        text = rest;

        Some(Part::Text(plain))
    })
}

pub(super) fn required_details(text: &str) -> impl Iterator<Item = &str> {
    placeholders(text).filter_map(|part| match part {
        Part::Detail { name, fallback: None } => Some(name),
        _ => None,
    })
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

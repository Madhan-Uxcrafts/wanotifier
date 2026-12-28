use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::Contact;

/// Extra detail a company keeps about a contact, such as `city` or `date_of_birth`.
#[model]
pub struct ContactAttribute {
    pub id: i64,
    pub contact_id: i64,
    pub name: String,
    pub value: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub contact: BelongsTo<Contact>,
}

impl ContactAttribute {
    pub fn is_valid_name(name: &str) -> bool {
        (1..=50).contains(&name.len())
            && name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    }

    pub async fn names_for(company_id: i64) -> laravel::Result<Vec<String>> {
        ContactAttribute::query()
            .has_where(ContactAttribute::contact, Contact::company_id.eq(company_id))
            .distinct()
            .order_by(ContactAttribute::name)
            .pluck(ContactAttribute::name)
            .await
    }
}

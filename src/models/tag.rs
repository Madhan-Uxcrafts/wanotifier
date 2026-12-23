use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Contact;

pub const TAG_COLORS: [&str; 8] = ["slate", "red", "amber", "emerald", "sky", "indigo", "violet", "pink"];

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub contacts: BelongsToMany<Contact>,
}

#[factory(Tag)]
pub struct TagFactory;

impl TagFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Tag> {
        create!(Tag {
            name: fake.unique().word(),
            color: "sky",
        })
    }
}

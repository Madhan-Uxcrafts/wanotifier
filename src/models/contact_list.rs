use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Contact;

#[model]
pub struct ContactList {
    pub id: i64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub contacts: BelongsToMany<Contact>,
}

#[factory(ContactList)]
pub struct ContactListFactory;

impl ContactListFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ContactList> {
        create!(ContactList {
            name: fake.unique().company()
        })
    }
}

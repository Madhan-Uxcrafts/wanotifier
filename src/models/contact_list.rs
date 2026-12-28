use laravel::model::{BelongsTo, BelongsToMany, Faker, IntoCreate, ModelList, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Company, Contact};

#[model]
pub struct ContactList {
    pub id: i64,
    pub company_id: i64,
    pub name: String,
    #[default]
    pub is_default: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to_many]
    pub contacts: BelongsToMany<Contact>,
}

impl ContactList {
    /// The list that holds contacts nobody assigned to one, created the first time it's needed...
    pub async fn default_for(company_id: i64) -> laravel::Result<ContactList> {
        let company = ContactList::company_id.eq(company_id);

        if let Some(list) = ContactList::first_where(company.clone() & ContactList::is_default.eq(true)).await? {
            return Ok(list);
        }

        ContactList::update_or_create(
            company & ContactList::name.eq("Default"),
            create!(ContactList { is_default: true, .. }),
        )
        .await
    }

    pub async fn ids_in(company_id: i64, ids: &[i64]) -> laravel::Result<Vec<i64>> {
        let lists = ContactList::query()
            .filter(ContactList::company_id.eq(company_id) & ContactList::id.is_in(ids))
            .get()
            .await?;

        Ok(lists.keys())
    }
}

#[factory(ContactList)]
pub struct ContactListFactory;

impl ContactListFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ContactList> {
        create!(ContactList {
            company: Company::factory(),
            name: fake.unique().company()
        })
    }
}

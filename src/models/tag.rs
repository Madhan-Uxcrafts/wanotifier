use laravel::model::{BelongsTo, BelongsToMany, Faker, IntoCreate, ModelList, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Company, Contact};

pub const TAG_COLORS: [&str; 8] = ["slate", "red", "amber", "emerald", "sky", "indigo", "violet", "pink"];

#[model]
pub struct Tag {
    pub id: i64,
    pub company_id: i64,
    pub name: String,
    pub color: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to_many]
    pub contacts: BelongsToMany<Contact>,
}

impl Tag {
    pub async fn ids_in(company_id: i64, ids: &[i64]) -> laravel::Result<Vec<i64>> {
        let tags = Tag::query()
            .filter(Tag::company_id.eq(company_id) & Tag::id.is_in(ids))
            .get()
            .await?;

        Ok(tags.keys())
    }
}

#[factory(Tag)]
pub struct TagFactory;

impl TagFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Tag> {
        create!(Tag {
            company: Company::factory(),
            name: fake.unique().word(),
            color: "sky",
        })
    }
}

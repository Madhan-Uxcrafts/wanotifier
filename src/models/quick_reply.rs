use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Company, MessageContent};

/// A saved answer that members insert in the inbox by typing `/` and its shortcut.
#[model]
pub struct QuickReply {
    pub id: i64,
    pub company_id: i64,
    pub shortcut: String,
    pub content: MessageContent,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
}

#[factory(QuickReply)]
pub struct QuickReplyFactory;

impl QuickReplyFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<QuickReply> {
        create!(QuickReply {
            company: Company::factory(),
            shortcut: fake.unique().slug(),
            content: MessageContent::text("Thanks for writing to us!"),
        })
    }
}

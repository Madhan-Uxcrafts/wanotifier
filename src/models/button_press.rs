use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Company, Message};

/// A reply button that a contact pressed under a template message. Pressing it again doesn't count.
#[model]
pub struct ButtonPress {
    pub id: i64,
    pub company_id: i64,
    /// The template message with the button.
    pub message_id: i64,
    pub button: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub message: BelongsTo<Message>,
}

use laravel::model::model;
use laravel::time::Timestamp;

/// How many template messages a company queued at once. Counting `Message`s instead would let a company
/// win back its allowance by deleting a broadcast or a contact, which deletes their messages too.
#[model]
pub struct TemplateSend {
    pub id: i64,
    pub company_id: i64,
    pub messages: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

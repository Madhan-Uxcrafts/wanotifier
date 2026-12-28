use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Company, Role};

/// An unaccepted offer to join a company. Only a hash of the emailed token is stored.
#[model]
pub struct Invitation {
    pub id: i64,
    pub company_id: i64,
    pub email: String,
    pub role: Role,
    #[serde(skip)]
    pub token_hash: String,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
}

use laravel::auth::Authenticatable;
use laravel::hash::PasswordHash;
use laravel::model::{BelongsTo, model};
use laravel::str;
use laravel::time::Timestamp;
use sha2::{Digest, Sha256};

use crate::models::Company;

/// Lets another system act for a company through `/api/v1`. Only a hash of the key is stored.
#[model]
pub struct ApiKey {
    pub id: i64,
    pub company_id: i64,
    pub name: String,
    #[serde(skip)]
    pub token_hash: String,
    pub last_four: String,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
}

impl ApiKey {
    pub fn generate() -> String {
        format!("key_{}", str::random(48))
    }

    pub fn hash(token: &str) -> String {
        hex::encode(Sha256::digest(token))
    }
}

impl Authenticatable for ApiKey {
    type Id = i64;

    fn auth_id(&self) -> i64 {
        self.id
    }

    fn auth_password(&self) -> Option<&PasswordHash> {
        None
    }

    fn remember_token(&self) -> Option<&str> {
        None
    }
}

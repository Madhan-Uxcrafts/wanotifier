use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use sha2::{Digest, Sha256};

use crate::models::{Company, CompanyStatus, Role};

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

impl Invitation {
    pub const DAYS_VALID: i64 = 7;

    pub fn hash(token: &str) -> String {
        hex::encode(Sha256::digest(token))
    }

    /// The invitation an emailed link opens, with its company, unless it can no longer be accepted.
    pub async fn for_token(token: &str) -> laravel::Result<Option<Invitation>> {
        let invitation = Invitation::query()
            .with(Invitation::company)
            .filter(Invitation::token_hash.eq(Invitation::hash(token)))
            .filter(Invitation::expires_at.gt(laravel::now()))
            .first()
            .await?;

        Ok(invitation.filter(|invitation| invitation.company.status == CompanyStatus::Active))
    }
}

use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Company, User};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AdminActionKind {
    Suspended,
    Reactivated,
    LimitChanged,
}

/// Something a super admin did to a company. The names are copied, so the log outlives both of them.
#[model]
pub struct AdminAction {
    pub id: i64,
    pub user_id: Option<u64>,
    pub user_name: String,
    pub company_id: Option<i64>,
    pub company_name: String,
    pub action: AdminActionKind,
    pub details: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl AdminAction {
    /// Call it in the transaction that makes the change, so that neither is saved without the other.
    pub async fn record(
        user: &User,
        company: &Company,
        action: AdminActionKind,
        details: Option<String>,
    ) -> laravel::Result<()> {
        create!(AdminAction {
            user_id: user.id,
            user_name: &user.name,
            company_id: company.id,
            company_name: &company.name,
            action,
            details,
        })
        .await?;

        Ok(())
    }
}

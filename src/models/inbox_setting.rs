use laravel::model::{BelongsTo, BelongsToMany, create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Company, Team, User};

/// Whom new and reopened chats go to, in turn.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AutoAssign {
    Off,
    Everyone,
    Agents,
    /// The people in `InboxSetting::users`.
    People,
    Team,
}

/// How one company's inbox works.
#[model]
pub struct InboxSetting {
    pub id: i64,
    pub company_id: i64,
    #[default]
    pub auto_assign: AutoAssign,
    pub auto_assign_team_id: Option<i64>,
    /// Who got the last chat automatically. The turn goes in the order of the user IDs.
    pub last_assigned_user_id: Option<u64>,
    /// Shows contacts blue ticks once a member opens their chat.
    #[default]
    pub sends_read_receipts: bool,
    /// Saves people who write for the first time as contacts.
    #[default]
    pub saves_new_contacts: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub auto_assign_team: BelongsTo<Option<Team>>,
    #[belongs_to_many]
    pub users: BelongsToMany<User>,
}

impl InboxSetting {
    /// The company's settings, created with the defaults the first time they're needed.
    pub async fn of(company_id: i64) -> laravel::Result<InboxSetting> {
        InboxSetting::first_or_create(InboxSetting::company_id.eq(company_id), create!(InboxSetting { .. })).await
    }

    pub fn is_assigning(&self) -> bool {
        self.auto_assign != AutoAssign::Off
    }
}

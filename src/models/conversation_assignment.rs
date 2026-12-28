use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Company, Conversation, Team, User};

/// One change of who handles a chat. `actions::assignments` writes them.
#[model]
pub struct ConversationAssignment {
    pub id: i64,
    pub company_id: i64,
    pub conversation_id: i64,
    /// Who made the change, or `None` when it was automatic.
    pub user_id: Option<u64>,
    #[default]
    pub automatic: bool,
    pub from_user_id: Option<u64>,
    pub to_user_id: Option<u64>,
    pub from_team_id: Option<i64>,
    pub to_team_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub conversation: BelongsTo<Conversation>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
    #[belongs_to]
    pub from_user: BelongsTo<Option<User>>,
    #[belongs_to]
    pub to_user: BelongsTo<Option<User>>,
    #[belongs_to]
    pub from_team: BelongsTo<Option<Team>>,
    #[belongs_to]
    pub to_team: BelongsTo<Option<Team>>,
}

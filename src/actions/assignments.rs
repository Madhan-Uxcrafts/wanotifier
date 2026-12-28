use laravel::db::{self, col};
use laravel::model::{ModelList, create, row, update};
use laravel::prelude::*;

use crate::models::{AutoAssign, Company, Conversation, ConversationAssignment, InboxSetting, Role, Team, User};

/// Who handles a chat: a person, a team, both, or nobody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Assignee {
    pub user_id: Option<u64>,
    pub team_id: Option<i64>,
}

impl Assignee {
    pub fn nobody() -> Assignee {
        Assignee::default()
    }

    pub fn person(user_id: u64) -> Assignee {
        Assignee {
            user_id: Some(user_id),
            team_id: None,
        }
    }

    /// Everyone in the team sees the chat, and it stays without a person until one of them takes it.
    pub fn team(team_id: i64) -> Assignee {
        Assignee {
            user_id: None,
            team_id: Some(team_id),
        }
    }
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum CannotAssign {
    #[error("Choose someone who works in this company.")]
    NotAMember,
    #[error("Choose one of this company's teams.")]
    UnknownTeam,
}

/// Gives a chat to a person or a team, and records the change. `by` is the member who does it, or `None` when it
/// happens automatically. Fails with `CannotAssign` for someone outside the company.
pub async fn assign(conversation: &mut Conversation, to: Assignee, by: Option<&User>) -> laravel::Result<()> {
    *conversation = db::transaction(async |_| {
        // Someone who is being removed is either gone already, or their removal waits and then sees this chat. Locking
        // the chat second, as a removal does, keeps the two from waiting for each other...
        ensure_exists(conversation.company_id, to).await?;
        let mut conversation = conversation.lock().await?;

        let from = Assignee {
            user_id: conversation.assigned_user_id,
            team_id: conversation.assigned_team_id,
        };
        if from == to {
            return Ok(conversation);
        }

        update!(conversation {
            assigned_user_id: to.user_id,
            assigned_team_id: to.team_id,
        })
        .await?;
        create!(ConversationAssignment {
            company_id: conversation.company_id,
            conversation: &conversation,
            user_id: by.map(|user| user.id),
            automatic: by.is_none(),
            from_user_id: from.user_id,
            to_user_id: to.user_id,
            from_team_id: from.team_id,
            to_team_id: to.team_id,
        })
        .await?;

        Ok(conversation)
    })
    .await?;

    Ok(())
}

/// Gives a chat that starts to the next person in turn. Without anyone to take it, the chat stays as it is.
pub async fn assign_next(conversation: &mut Conversation, settings: &InboxSetting) -> laravel::Result<()> {
    if settings.auto_assign == AutoAssign::Off {
        return Ok(());
    }

    let assigned = db::transaction(async |_| {
        // Chats that arrive at once wait here for each other, so that everyone gets their turn...
        let mut settings = InboxSetting::query()
            .filter(InboxSetting::id.eq(settings.id))
            .lock_for_update()
            .first_or_fail()
            .await?;
        let mut assigned = conversation.clone();

        for user_id in in_turn(&settings).await? {
            let to = Assignee {
                user_id: Some(user_id),
                team_id: settings
                    .auto_assign_team_id
                    .filter(|_| settings.auto_assign == AutoAssign::Team),
            };

            match assign(&mut assigned, to, None).await {
                Ok(()) => {
                    update!(settings {
                        last_assigned_user_id: user_id
                    })
                    .await?;
                    break;
                }
                // They were removed a moment ago...
                Err(error) if error.is::<CannotAssign>() => {}
                Err(error) => return Err(error),
            }
        }

        Ok(assigned)
    })
    .await?;
    *conversation = assigned;

    Ok(())
}

/// Everyone who may get a chat now, starting with whoever's turn it is.
async fn in_turn(settings: &InboxSetting) -> laravel::Result<Vec<u64>> {
    let members = User::companies.exists_where(Company::id.eq(settings.company_id));
    let candidates = User::query().filter(members).order_by(User::id);

    let candidates = match settings.auto_assign {
        AutoAssign::Off => return Ok(Vec::new()),
        AutoAssign::Everyone => candidates,
        AutoAssign::Agents => {
            let agents = db::table("memberships")
                .select(["user_id"])
                .filter(col("company_id").eq(settings.company_id) & col("role").eq(Role::Agent));

            candidates.filter(User::id.is_in(agents))
        }
        AutoAssign::People => candidates.filter(User::id.is_in(settings.users().get().await?.keys())),
        AutoAssign::Team => {
            let team = db::table("team_user")
                .select(["user_id"])
                .filter(col("team_id").eq(settings.auto_assign_team_id));

            candidates.filter(User::id.is_in(team))
        }
    };

    let mut ids: Vec<u64> = candidates.pluck(User::id).await?;
    if let Some(last) = settings.last_assigned_user_id {
        let next = ids.partition_point(|id| *id <= last);
        ids.rotate_left(next);
    }

    Ok(ids)
}

/// Moves the open chats of a member who leaves to `to`, or to nobody, and takes their closed chats off them. Remove
/// them from the company first, in the same transaction.
pub async fn hand_over(company_id: i64, member: &User, to: Option<u64>, by: &User) -> laravel::Result<()> {
    if let Some(user_id) = to {
        ensure_exists(company_id, Assignee::person(user_id)).await?;
    }

    loop {
        let conversations = Conversation::query()
            .filter(Conversation::company_id.eq(company_id))
            .filter(Conversation::assigned_user_id.eq(member.id))
            .order_by(Conversation::id)
            .limit(500)
            .lock_for_update()
            .get()
            .await?;
        if conversations.is_empty() {
            return Ok(());
        }

        let (open, closed): (Vec<_>, Vec<_>) = conversations.into_iter().partition(Conversation::is_open);
        for (conversations, to) in [(open, to), (closed, None)] {
            if conversations.is_empty() {
                continue;
            }

            update!(Conversation::query().filter(Conversation::id.is_in(conversations.keys())) {
                assigned_user_id: to
            })
            .await?;
            let changes = conversations.iter().map(|conversation| {
                row!(ConversationAssignment {
                    company_id: company_id,
                    conversation: conversation,
                    user_id: by.id,
                    from_user_id: member.id,
                    to_user_id: to,
                    from_team_id: conversation.assigned_team_id,
                    to_team_id: conversation.assigned_team_id,
                })
            });
            ConversationAssignment::insert(changes).await?;
        }
    }
}

async fn ensure_exists(company_id: i64, assignee: Assignee) -> laravel::Result<()> {
    if let Some(user_id) = assignee.user_id {
        let member: Option<u64> = db::table("memberships")
            .filter(col("company_id").eq(company_id) & col("user_id").eq(user_id))
            .shared_lock()
            .value("user_id")
            .await?;
        if member.is_none() {
            return Err(CannotAssign::NotAMember.into());
        }
    }

    if let Some(team_id) = assignee.team_id {
        let is_known = Team::query()
            .filter(Team::company_id.eq(company_id) & Team::id.eq(team_id))
            .exists()
            .await?;
        if !is_known {
            return Err(CannotAssign::UnknownTeam.into());
        }
    }

    Ok(())
}

use std::collections::{HashMap, HashSet};

use laravel::db::{self, Builder, Driver, col};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::models::{Company, Direction, MessageStatus, User};

/// Every timezone is a multiple of this many seconds away from UTC.
const QUARTER_HOUR: i64 = 900;

/// Whose work, and from which day to which, both included, on the company's own calendar.
pub struct Period {
    pub from: Date,
    pub to: Date,
    pub team_id: Option<i64>,
    pub user_id: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MemberPerformance {
    pub id: u64,
    pub name: String,
    /// They have left the company since.
    pub former: bool,
    pub messages: i64,
    pub chats: i64,
    pub first_replies: i64,
    /// The average, or `None` without any first reply.
    pub first_reply_seconds: Option<i64>,
    pub assigned: i64,
    pub passed_on: i64,
}

#[derive(Debug, Serialize)]
pub struct TeamPerformance {
    pub members: Vec<MemberPerformance>,
    pub total: MemberPerformance,
    /// The messages these people sent in each hour of the day.
    pub hours: Vec<i64>,
}

/// What people did in the period. Only messages that a member wrote count, never automatic ones or broadcasts.
pub async fn report(company: &Company, period: &Period) -> laravel::Result<TeamPerformance> {
    let since = period.from.in_tz(&company.timezone)?.timestamp();
    let until = period.to.tomorrow()?.in_tz(&company.timezone)?.timestamp();
    let within = |table: &str| {
        db::table(table)
            .filter(col("company_id").eq(company.id))
            .filter(col("created_at").ge(since) & col("created_at").lt(until))
    };
    let sent = || {
        within("messages")
            .filter(col("direction").eq(Direction::Outbound) & col("status").ne(MessageStatus::Failed))
            .filter(col("campaign_id").is_null() & col("user_id").is_not_null())
    };

    let messages: HashMap<u64, (i64, i64)> = sent()
        .group_by(["user_id"])
        .select((
            "user_id",
            col("*").count().alias("messages"),
            col("contact_id").count_distinct().alias("chats"),
        ))
        .get::<(u64, i64, i64)>()
        .await?
        .into_iter()
        .map(|(id, messages, chats)| (id, (messages, chats)))
        .collect();
    let first_replies: HashMap<u64, (i64, i64)> = within("first_replies")
        .group_by(["user_id"])
        .select((
            "user_id",
            col("*").count().alias("replies"),
            db::raw!("cast(sum(waited_seconds) as bigint)").alias("seconds"),
        ))
        .get::<(u64, i64, i64)>()
        .await?
        .into_iter()
        .map(|(id, replies, seconds)| (id, (replies, seconds)))
        .collect();
    // Moving a chat between teams without changing the person is nobody's gain or loss...
    let changes = || within("conversation_assignments").filter(col("from_user_id").is_distinct_from(col("to_user_id")));
    let assigned = count_by(changes(), "to_user_id").await?;
    let passed_on = count_by(changes(), "from_user_id").await?;

    let active: HashSet<u64> = messages
        .keys()
        .chain(first_replies.keys())
        .chain(assigned.keys())
        .chain(passed_on.keys())
        .copied()
        .collect();
    let mut members = Vec::new();
    for (user, former) in people(company, period, &active).await? {
        let (messages, chats) = messages.get(&user.id).copied().unwrap_or_default();
        let (first_replies, seconds) = first_replies.get(&user.id).copied().unwrap_or_default();

        members.push((
            MemberPerformance {
                id: user.id,
                name: user.name,
                former,
                messages,
                chats,
                first_replies,
                first_reply_seconds: (first_replies > 0).then(|| seconds / first_replies.max(1)),
                assigned: assigned.get(&user.id).copied().unwrap_or(0),
                passed_on: passed_on.get(&user.id).copied().unwrap_or(0),
            },
            seconds,
        ));
    }

    let ids: Vec<u64> = members.iter().map(|(member, _)| member.id).collect();
    let sent = || sent().filter(col("user_id").is_in(&ids));
    // Several people can answer in the same chat, so the total isn't the sum...
    let chats: i64 = sent().value(col("contact_id").count_distinct()).await?.unwrap_or(0);
    let hours = busiest_hours(sent(), &company.timezone).await?;

    let first_replies = members.iter().map(|(member, _)| member.first_replies).sum::<i64>();
    let seconds = members.iter().map(|(_, seconds)| seconds).sum::<i64>();
    let members: Vec<_> = members.into_iter().map(|(member, _)| member).collect();
    let total = MemberPerformance {
        messages: members.iter().map(|member| member.messages).sum(),
        chats,
        first_replies,
        first_reply_seconds: (first_replies > 0).then(|| seconds / first_replies.max(1)),
        assigned: members.iter().map(|member| member.assigned).sum(),
        passed_on: members.iter().map(|member| member.passed_on).sum(),
        ..MemberPerformance::default()
    };

    Ok(TeamPerformance { members, total, hours })
}

async fn count_by(changes: Builder, column: &'static str) -> laravel::Result<HashMap<u64, i64>> {
    Ok(changes
        .filter(col(column).is_not_null())
        .group_by([column])
        .select((column, col("*").count().alias("changes")))
        .get::<(u64, i64)>()
        .await?
        .into_iter()
        .collect())
}

/// Everyone the report is about, with whether they have left. People who left show up only if they did something.
async fn people(company: &Company, period: &Period, active: &HashSet<u64>) -> laravel::Result<Vec<(User, bool)>> {
    let members: HashSet<u64> = company.users().query().pluck(User::id).await?.into_iter().collect();
    let former: Vec<u64> = active
        .difference(&members)
        .copied()
        .filter(|_| period.team_id.is_none() && period.user_id.is_none())
        .collect();
    let ids: Vec<u64> = members
        .iter()
        .copied()
        .filter(|id| period.user_id.is_none_or(|user_id| user_id == *id))
        .chain(former)
        .collect();

    let users = User::query()
        .filter(User::id.is_in(&ids))
        .when_some(period.team_id, |users, team_id| {
            let team = db::table("team_user")
                .select(["user_id"])
                .filter(col("team_id").eq(team_id));

            users.filter(User::id.is_in(team))
        })
        .order_by(User::name)
        .order_by(User::id)
        .get()
        .await?;

    Ok(users
        .into_iter()
        .map(|user| {
            let former = !members.contains(&user.id);

            (user, former)
        })
        .collect())
}

async fn busiest_hours(messages: Builder, timezone: &str) -> laravel::Result<Vec<i64>> {
    let quarter = match db::default_connection()?.driver() {
        Driver::Sqlite => db::raw!("cast(strftime('%s', created_at) as integer) / 900"),
        _ => db::raw!("cast(floor(extract(epoch from created_at) / 900) as bigint)"),
    };
    // Grouping by a subquery's column spares PostgreSQL from comparing two copies of the expression...
    let quarters = messages.select([quarter.alias("quarter")]);
    let counts: Vec<(i64, i64)> = db::table(db::sub(quarters, "sent"))
        .group_by(["quarter"])
        .select(("quarter", col("*").count().alias("messages")))
        .get()
        .await?;

    // The clock may change within the period, so each quarter of an hour is converted on its own...
    let mut hours = vec![0; 24];
    for (quarter, messages) in counts {
        let local = Timestamp::from_second(quarter * QUARTER_HOUR)?.in_tz(timezone)?;
        hours[usize::try_from(local.hour())?] += messages;
    }

    Ok(hours)
}

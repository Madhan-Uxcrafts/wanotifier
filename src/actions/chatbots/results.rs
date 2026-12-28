use std::collections::HashMap;

use laravel::db::{self, col};
use laravel::model::Relation;
use serde::Serialize;

use crate::models::{Chatbot, ChatbotSession, ChatbotVisit, Direction, Message, MessageStatus, SessionStatus};

const RECENT_ERRORS: u64 = 20;

/// What happened at one step, over all versions.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct StepResult {
    pub step: String,
    pub kind: String,
    pub visits: i64,
    /// How often it was left by each path.
    pub outcomes: Vec<(String, i64)>,
    pub errors: i64,
    /// Contacts who are at this step now.
    pub present: i64,
    /// Conversations that ended while the bot waited here for an answer, because it never came or was cut short.
    pub abandoned: i64,
}

pub async fn by_step(chatbot: &Chatbot) -> laravel::Result<Vec<StepResult>> {
    let outcomes: Vec<(String, String, Option<String>, i64, i64)> = db::table("chatbot_visits")
        .filter(col("chatbot_id").eq(chatbot.id))
        .group_by(["step", "kind", "outcome"])
        .select((
            "step",
            "kind",
            "outcome",
            col("*").count().alias("visits"),
            col("error").count().alias("errors"),
        ))
        .get()
        .await?;
    let sessions: Vec<(Option<String>, SessionStatus, i64)> = db::table("chatbot_sessions")
        .filter(col("chatbot_id").eq(chatbot.id))
        .group_by(["step", "status"])
        .select(("step", "status", col("*").count().alias("sessions")))
        .get()
        .await?;

    let mut results: Vec<StepResult> = Vec::new();
    for (step, kind, outcome, visits, errors) in outcomes {
        let position = results
            .iter()
            .position(|result| result.step == step && result.kind == kind);
        let index = position.unwrap_or_else(|| {
            results.push(StepResult {
                step,
                kind,
                ..StepResult::default()
            });
            results.len() - 1
        });

        let result = &mut results[index];
        result.visits += visits;
        result.errors += errors;
        if let Some(outcome) = outcome {
            result.outcomes.push((outcome, visits));
        }
    }

    for (step, status, count) in sessions {
        let Some(result) = results.iter_mut().find(|result| Some(&result.step) == step.as_ref()) else {
            continue;
        };
        if SessionStatus::GOING.contains(&status) || status == SessionStatus::Paused {
            result.present += count;
        } else if result.kind == "question" && status != SessionStatus::Finished {
            result.abandoned += count;
        }
    }

    results.sort_by(|a, b| b.visits.cmp(&a.visits).then_with(|| a.step.cmp(&b.step)));
    Ok(results)
}

/// Something that went wrong in one conversation.
#[derive(Debug, Serialize)]
pub struct Problem {
    pub session_id: i64,
    pub contact: String,
    pub step: Option<String>,
    pub error: String,
    pub at: laravel::time::Timestamp,
}

/// The latest steps that failed and bot messages that didn't arrive.
pub async fn problems(chatbot: &Chatbot) -> laravel::Result<Vec<Problem>> {
    let visits = ChatbotVisit::query()
        .filter(ChatbotVisit::chatbot_id.eq(chatbot.id) & ChatbotVisit::error.is_not_null())
        .with(ChatbotVisit::chatbot_session.with(ChatbotSession::contact))
        .order_by(ChatbotVisit::id.desc())
        .limit(RECENT_ERRORS)
        .get()
        .await?;
    let messages = Message::query()
        .filter(Message::company_id.eq(chatbot.company_id) & Message::direction.eq(Direction::Outbound))
        .filter(Message::status.eq(MessageStatus::Failed))
        .has_where(Message::chatbot_session, ChatbotSession::chatbot_id.eq(chatbot.id))
        .with(Message::contact)
        .order_by(Message::id.desc())
        .limit(RECENT_ERRORS)
        .get()
        .await?;

    let mut problems: Vec<Problem> = visits
        .into_iter()
        .map(|visit| Problem {
            session_id: visit.chatbot_session_id,
            contact: visit.chatbot_session.contact.name.clone(),
            step: Some(visit.step.clone()),
            error: visit.error.clone().unwrap_or_default(),
            at: visit.updated_at,
        })
        .collect();
    problems.extend(messages.into_iter().filter_map(|message| {
        Some(Problem {
            session_id: message.chatbot_session_id?,
            contact: message.contact.name.clone(),
            step: None,
            error: message
                .error
                .clone()
                .unwrap_or_else(|| "WhatsApp couldn't deliver a message.".to_owned()),
            at: message.updated_at,
        })
    }));
    problems.sort_by_key(|problem| std::cmp::Reverse(problem.at));
    problems.truncate(usize::try_from(RECENT_ERRORS)?);

    Ok(problems)
}

/// How many conversations each chatbot of a company has had.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Totals {
    pub in_progress: i64,
    pub finished: i64,
    pub contacts: i64,
}

pub async fn totals(company_id: i64) -> laravel::Result<HashMap<i64, Totals>> {
    let mut totals: HashMap<i64, Totals> = HashMap::new();

    let by_status: Vec<(i64, SessionStatus, i64)> = db::table("chatbot_sessions")
        .filter(col("company_id").eq(company_id))
        .group_by(["chatbot_id", "status"])
        .select(("chatbot_id", "status", col("*").count().alias("sessions")))
        .get()
        .await?;
    for (chatbot_id, status, count) in by_status {
        let total = totals.entry(chatbot_id).or_default();
        if SessionStatus::GOING.contains(&status) || status == SessionStatus::Paused {
            total.in_progress += count;
        } else {
            total.finished += count;
        }
    }

    let contacts: Vec<(i64, i64)> = db::table("chatbot_sessions")
        .filter(col("company_id").eq(company_id))
        .group_by(["chatbot_id"])
        .select(("chatbot_id", col("contact_id").count_distinct().alias("contacts")))
        .get()
        .await?;
    for (chatbot_id, count) in contacts {
        totals.entry(chatbot_id).or_default().contacts = count;
    }

    Ok(totals)
}

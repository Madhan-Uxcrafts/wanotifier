use std::collections::BTreeMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str;
use laravel::time::Timestamp;

use super::calls::{Call, Outcome};
use super::{busy_until, checks, choice_id, end, live_version, locked_conversation, start};
use crate::actions::assignments::{self, Assignee};
use crate::actions::inbox::MissingDetail;
use crate::actions::sending_limits::LimitReached;
use crate::actions::{contacts, inbox, outgoing_webhooks, templates};
use crate::jobs::AdvanceChatbot;
use crate::models::chatbot_flow::map_choice_ids;
use crate::models::{
    Answer, AnswerKind, Chatbot, ChatbotSession, ChatbotVersion, ChatbotVisit, Company, Contact, ContactAttribute,
    ContactList, Conversation, ConversationStatus, Flow, Message, MessageContent, MessageSource, MessageStatus, Person,
    SessionStatus, Step, StepAction, Tag, TemplateStatus, TemplateValues,
};

/// How many steps a bot may take after each message from the contact.
pub const MAX_STEPS: i32 = 100;
const MAX_ATTRIBUTE: usize = 500;
/// The longest delay that every queue supports. The scheduler wakes sessions that sleep longer.
const MAX_DELAY: i64 = 15 * 60;
/// How long to hold the next message back until the one before it has left, so that they arrive in order.
const ORDER_SECONDS: i64 = 60;

/// What to do after a transaction.
enum Next {
    Continue,
    Call(Call),
    Rest,
}

/// Where a step leads: along one of its paths, to the end, or nowhere yet.
enum Exit {
    By(&'static str),
    /// By an output that wasn't known in advance, or after something went wrong.
    With {
        output: String,
        detail: Option<String>,
        error: Option<String>,
    },
    End(SessionStatus, Option<String>),
    Wait(Next),
}

/// Carries out steps until the session waits or ends. Each step is a transaction of its own, which looks again at what
/// there is to do, so an interrupted run goes on after the last step that was finished.
pub async fn run(session_id: i64) -> laravel::Result<()> {
    let mut called: Option<(String, Outcome)> = None;

    loop {
        let next =
            db::transaction_with_attempts(3, async |_| Box::pin(advance(session_id, called.as_ref())).await).await?;
        called = match next {
            Next::Continue => None,
            Next::Call(call) => {
                let outcome = call.make().await;
                Some((call.id, outcome))
            }
            Next::Rest => return Ok(()),
        };
    }
}

/// Ends a session whose step keeps failing because of a fault in the app.
pub async fn give_up(session_id: i64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Some(mut session) = locked(session_id).await?.map(|(session, _)| session) else {
            return Ok(());
        };
        if is_due(&session) || matches!(session.status, SessionStatus::Running | SessionStatus::Calling) {
            end(
                &mut session,
                SessionStatus::Failed,
                Some("Something went wrong on our side."),
            )
            .await?;
        }

        Ok(())
    })
    .await
}

/// When the question that the session is at expires, if it were asked now.
pub(super) async fn question_expires(session: &ChatbotSession) -> laravel::Result<Timestamp> {
    let version = ChatbotVersion::find_or_fail(session.chatbot_version_id).await?;
    let step = session.step.as_deref().and_then(|key| version.flow.step(key));
    let minutes = match step.map(|step| &step.action) {
        Some(StepAction::Question { timeout_minutes, .. }) => *timeout_minutes,
        _ => 0,
    };

    Ok(laravel::now().plus(minutes.minutes()).timestamp())
}

async fn locked(session_id: i64) -> laravel::Result<Option<(ChatbotSession, Conversation)>> {
    let Some(session) = ChatbotSession::find(session_id).await? else {
        return Ok(None);
    };
    let Some(conversation) = locked_conversation(session.contact_id).await? else {
        return Ok(None);
    };
    let session = ChatbotSession::query()
        .filter(ChatbotSession::id.eq(session_id))
        .lock_for_update()
        .first()
        .await?;

    Ok(session.map(|session| (session, conversation)))
}

fn is_due(session: &ChatbotSession) -> bool {
    session.wake_at.is_some_and(|at| at <= laravel::now().timestamp()) && SessionStatus::GOING.contains(&session.status)
}

async fn advance(session_id: i64, called: Option<&(String, Outcome)>) -> laravel::Result<Next> {
    let Some((mut session, conversation)) = locked(session_id).await? else {
        return Ok(Next::Rest);
    };
    let answer_to_call = called
        .filter(|(id, _)| session.status == SessionStatus::Calling && session.call_id.as_ref() == Some(id))
        .map(|(_, outcome)| outcome.clone());
    let has_work = session.status == SessionStatus::Running || answer_to_call.is_some() || is_due(&session);
    if !has_work || !SessionStatus::GOING.contains(&session.status) {
        return Ok(Next::Rest);
    }

    let company = Company::find_or_fail(session.company_id).await?;
    if company.is_suspended() {
        end(&mut session, SessionStatus::Stopped, Some("This company is suspended.")).await?;
        return Ok(Next::Rest);
    }

    let version = ChatbotVersion::find_or_fail(session.chatbot_version_id).await?;
    let flow: &Flow = &version.flow;
    let Some(step) = session.step.as_deref().and_then(|key| flow.step(key)) else {
        end(&mut session, SessionStatus::Finished, None).await?;
        return Ok(Next::Rest);
    };
    let contact = Contact::find_or_fail(session.contact_id).await?;

    let mut walk = Walk {
        session,
        conversation,
        contact,
        company,
    };
    let exit = match walk.session.status {
        SessionStatus::Waiting => {
            update!(walk.session { prompted: false }).await?;
            Exit::By("timeout")
        }
        SessionStatus::Sleeping => {
            update!(walk.session { prompted: false }).await?;
            Exit::By("next")
        }
        SessionStatus::Calling => {
            // Nobody knows whether an interrupted call arrived, so it isn't made twice...
            let outcome = answer_to_call.unwrap_or_else(|| Err("The call was interrupted.".to_owned()));
            walk.finish_call(outcome).await?
        }
        _ if walk.session.input.is_some() => walk.hear(step).await?,
        _ => walk.take(step).await?,
    };

    walk.leave(step, exit).await
}

struct Walk {
    session: ChatbotSession,
    conversation: Conversation,
    contact: Contact,
    company: Company,
}

impl Walk {
    async fn person(&self) -> laravel::Result<Person> {
        Person::of(&self.contact, self.session.last_answer.clone()).await
    }

    /// Carries out a step that the session has just reached.
    async fn take(&mut self, step: &Step) -> laravel::Result<Exit> {
        let sends = matches!(
            step.action,
            StepAction::Message { .. } | StepAction::Template { .. } | StepAction::Question { .. }
        );
        if sends {
            if self.previous_is_unsent().await? {
                self.queue_after(1).await?;
                return Ok(Exit::Wait(Next::Rest));
            }
            let is_template = matches!(step.action, StepAction::Template { .. });
            if !self.contact.subscribed && (is_template || !self.session.prompted) {
                return Ok(Exit::End(
                    SessionStatus::Stopped,
                    Some("The contact unsubscribed.".to_owned()),
                ));
            }
        }

        create!(ChatbotVisit {
            chatbot_id: self.session.chatbot_id,
            chatbot_session_id: self.session.id,
            step: &step.key,
            kind: step.action.kind(),
        })
        .await?;

        match &step.action {
            StepAction::Message { content } => Ok(match self.send(step, content).await? {
                Ok(()) => Exit::By("next"),
                Err(error) => failed(error),
            }),
            StepAction::Template {
                message_template_id,
                values,
            } => Ok(match self.send_template(*message_template_id, values).await? {
                Ok(()) => Exit::By("next"),
                Err(error) => failed(error),
            }),
            StepAction::Question {
                content,
                timeout_minutes,
                ..
            } => match self.send(step, content).await? {
                Ok(()) => self.wait_for_answer(0, *timeout_minutes).await,
                Err(error) => Ok(Exit::End(SessionStatus::Failed, Some(error))),
            },
            StepAction::Tags { add, remove } => {
                let add = Tag::ids_in(self.company.id, add).await?;
                let remove = Tag::ids_in(self.company.id, remove).await?;
                let contact = &self.contact;
                outgoing_webhooks::contact_changes(self.company.id, &[contact.id], async {
                    contacts::add_tags(&[contact.id], &add).await?;
                    contact.tags().detach(&remove).await
                })
                .await?;

                Ok(Exit::By("next"))
            }
            StepAction::Lists { add, remove } => {
                let add = ContactList::ids_in(self.company.id, add).await?;
                let remove = ContactList::ids_in(self.company.id, remove).await?;
                let contact = &self.contact;
                outgoing_webhooks::contact_changes(self.company.id, &[contact.id], async {
                    contacts::add_to_lists(&[contact.id], &add).await?;
                    contact.contact_lists().detach(&remove).await
                })
                .await?;

                Ok(Exit::By("next"))
            }
            StepAction::Attribute { name, value } => {
                let value = self.person().await?.fill(value);
                self.save(&BTreeMap::from([(name.clone(), value)])).await?;

                Ok(Exit::By("next"))
            }
            StepAction::Subscription { subscribed } => {
                let (contact, subscribed) = (&mut self.contact, *subscribed);
                outgoing_webhooks::contact_changes(self.company.id, &[contact.id], async {
                    update!(contact { subscribed }).await
                })
                .await?;

                Ok(Exit::By("next"))
            }
            StepAction::Wait { seconds } => {
                let ends = laravel::now().plus((*seconds).seconds());
                update!(self.session {
                    status: SessionStatus::Sleeping,
                    wake_at: ends.timestamp(),
                    queued_at: None::<Timestamp>,
                })
                .await?;
                if *seconds <= MAX_DELAY {
                    self.queue_after(*seconds).await?;
                }

                Ok(Exit::Wait(Next::Rest))
            }
            StepAction::Call { timeout_seconds, .. } => {
                let person = self.person().await?;
                let id = str::uuid7().to_string();
                let call = Call::prepare(id.clone(), &step.action, &person);
                let ends = laravel::now().plus((timeout_seconds + BUSY_SECONDS).seconds());
                update!(self.session {
                    status: SessionStatus::Calling,
                    call_id: id,
                    wake_at: ends.timestamp(),
                    queued_at: None::<Timestamp>,
                })
                .await?;

                Ok(call.map_or(Exit::By("failure"), |call| Exit::Wait(Next::Call(call))))
            }
            StepAction::Condition { all, rules } => {
                let now = laravel::now().in_tz(&self.company.timezone)?;

                Ok(if self.person().await?.meets(*all, rules, &now) {
                    Exit::By("match")
                } else {
                    Exit::By("otherwise")
                })
            }
            StepAction::HandOver { user_id } => self.hand_over(*user_id).await,
            StepAction::StartBot { chatbot_id } => self.start_other(*chatbot_id).await,
            StepAction::End => Ok(Exit::End(SessionStatus::Finished, None)),
        }
    }

    /// Looks at the contact's answer to the question that the session is at.
    async fn hear(&mut self, step: &Step) -> laravel::Result<Exit> {
        let answer = self.session.input.clone().unwrap_or_default();
        let StepAction::Question {
            content,
            answer: kind,
            attribute,
            retry_message,
            max_tries,
            timeout_minutes,
        } = &step.action
        else {
            update!(self.session { input: None::<Answer> }).await?;
            return Ok(Exit::Wait(Next::Continue));
        };

        // The choices that the contact saw had their details filled in...
        let asked = self.person().await?.fill_content(content.clone());
        if let Some(accepted) = kind.accept(&asked, &answer) {
            if let Some(attribute) = attribute {
                self.save(&BTreeMap::from([(attribute.clone(), accepted.value.clone())]))
                    .await?;
            }
            update!(self.session {
                input: None::<Answer>,
                last_answer: &accepted.value,
            })
            .await?;

            return Ok(Exit::With {
                output: accepted.output,
                detail: Some(accepted.value),
                error: None,
            });
        }

        let tries = self.session.tries + 1;
        update!(self.session { input: None::<Answer> }).await?;
        if tries >= *max_tries {
            return Ok(Exit::With {
                output: "invalid".to_owned(),
                detail: answer.text,
                error: None,
            });
        }

        let again = MessageContent::text(retry_message);
        // Choices are easier to make from the message that shows them...
        let sent = if *kind == AnswerKind::Choice {
            match self.send(step, &again).await? {
                Ok(()) => self.send(step, content).await?,
                failed => failed,
            }
        } else {
            self.send(step, &again).await?
        };

        match sent {
            Ok(()) => self.wait_for_answer(tries, *timeout_minutes).await,
            Err(error) => Ok(Exit::End(SessionStatus::Failed, Some(error))),
        }
    }

    async fn finish_call(&mut self, outcome: Outcome) -> laravel::Result<Exit> {
        update!(self.session { call_id: None::<String> }).await?;

        match outcome {
            Ok(values) => {
                self.save(&values).await?;

                Ok(Exit::By("success"))
            }
            Err(error) => Ok(Exit::With {
                output: "failure".to_owned(),
                detail: None,
                error: Some(error),
            }),
        }
    }

    /// Records how the session leaves the step, and moves it to the next one or ends it.
    async fn leave(&mut self, step: &Step, exit: Exit) -> laravel::Result<Next> {
        let (output, detail, error) = match exit {
            Exit::Wait(next) => return Ok(next),
            Exit::End(status, error) => {
                self.record(step, None, None, error.clone()).await?;
                end(&mut self.session, status, error.as_deref()).await?;

                return Ok(Next::Rest);
            }
            Exit::By(output) => (output.to_owned(), None, None),
            Exit::With { output, detail, error } => (output, detail, error),
        };
        self.record(step, Some(&output), detail, error.clone()).await?;

        let Some(next) = step.next(&output) else {
            let (status, error) = match output.as_str() {
                "timeout" => (SessionStatus::TimedOut, None),
                "failed" | "failure" => (SessionStatus::Failed, error),
                _ => (SessionStatus::Finished, None),
            };
            end(&mut self.session, status, error.as_deref()).await?;

            return Ok(Next::Rest);
        };

        let steps_taken = self.session.steps_taken + 1;
        if steps_taken >= MAX_STEPS {
            let error = format!("The bot took {MAX_STEPS} steps without waiting for an answer.");
            end(&mut self.session, SessionStatus::Failed, Some(&error)).await?;

            return Ok(Next::Rest);
        }

        update!(self.session {
            status: SessionStatus::Running,
            step: next,
            tries: 0,
            steps_taken,
            wake_at: busy_until(),
            queued_at: None::<Timestamp>,
        })
        .await?;

        Ok(Next::Continue)
    }

    /// Completes the visit that `take` began.
    async fn record(
        &self,
        step: &Step,
        outcome: Option<&str>,
        detail: Option<String>,
        error: Option<String>,
    ) -> laravel::Result<()> {
        let visit = ChatbotVisit::query()
            .filter(ChatbotVisit::chatbot_session_id.eq(self.session.id) & ChatbotVisit::step.eq(&step.key))
            .order_by(ChatbotVisit::id.desc())
            .first()
            .await?;

        if let Some(mut visit) = visit.filter(|visit| visit.outcome.is_none()) {
            update!(visit {
                outcome: outcome.map(str::to_owned),
                detail,
                error
            })
            .await?;
        }

        Ok(())
    }

    async fn wait_for_answer(&mut self, tries: i32, minutes: i64) -> laravel::Result<Exit> {
        update!(self.session {
            status: SessionStatus::Waiting,
            tries,
            wake_at: laravel::now().plus(minutes.minutes()).timestamp(),
            queued_at: None::<Timestamp>,
        })
        .await?;

        Ok(Exit::Wait(Next::Rest))
    }

    /// Sends free-form content, or returns why it can't be sent.
    async fn send(&self, step: &Step, content: &MessageContent) -> laravel::Result<Result<(), String>> {
        if !self.conversation.can_send_text() {
            return Ok(Err(
                "More than 24 hours had passed since the contact last wrote, so WhatsApp only allowed a template."
                    .to_owned(),
            ));
        }

        let content = self.person().await?.fill_content(content.clone()).normalized();
        let problems = checks::messages(content.validate(self.company.id, "content").await)?;
        if let Some(problem) = problems.into_iter().next() {
            return Ok(Err(problem));
        }

        let content = map_choice_ids(content, |id| choice_id(self.session.id, &step.key, id));
        let message = inbox::send_content(&self.contact, content, MessageSource::Chatbot).await?;
        self.sign(message).await?;

        Ok(Ok(()))
    }

    async fn send_template(&self, id: Option<i64>, values: &TemplateValues) -> laravel::Result<Result<(), String>> {
        let Some(template) = checks::template(self.company.id, id).await? else {
            return Ok(Err("The template was deleted.".to_owned()));
        };
        if template.status != TemplateStatus::Approved {
            return Ok(Err("The template isn't approved by WhatsApp.".to_owned()));
        }
        if !checks::messages(templates::check_values(&template, values).await)?.is_empty() {
            return Ok(Err("The template has changed and needs other values.".to_owned()));
        }

        match Box::pin(inbox::send_template(
            &self.contact,
            &template,
            values.clone(),
            MessageSource::Chatbot,
        ))
        .await
        {
            Ok(message) => {
                self.sign(message).await?;

                Ok(Ok(()))
            }
            Err(error) if error.is::<LimitReached>() || error.is::<MissingDetail>() => Ok(Err(error.to_string())),
            Err(error) => Err(error),
        }
    }

    /// Marks a message as this conversation's own.
    async fn sign(&self, message: Message) -> laravel::Result<()> {
        update!(Message::query().filter(Message::id.eq(message.id)) {
            chatbot_session_id: self.session.id
        })
        .await?;

        Ok(())
    }

    async fn previous_is_unsent(&self) -> laravel::Result<bool> {
        Message::query()
            .filter(Message::contact_id.eq(self.contact.id) & Message::chatbot_session_id.is_not_null())
            .filter(Message::status.eq(MessageStatus::Queued))
            .filter(Message::created_at.gt(laravel::now().minus(ORDER_SECONDS.seconds())))
            .exists()
            .await
    }

    async fn queue_after(&self, seconds: i64) -> laravel::Result<()> {
        AdvanceChatbot {
            chatbot_session: self.session.clone(),
        }
        .dispatch()
        .delay(seconds.seconds())
        .await?;

        Ok(())
    }

    /// Saves attributes of the contact, or removes those without a value.
    async fn save(&self, values: &BTreeMap<String, String>) -> laravel::Result<()> {
        if values.is_empty() {
            return Ok(());
        }

        outgoing_webhooks::contact_changes(self.company.id, &[self.contact.id], async {
            for (name, value) in values {
                let attribute = ContactAttribute::contact_id.eq(self.contact.id) & ContactAttribute::name.eq(name);
                let value: String = value.trim().chars().take(MAX_ATTRIBUTE).collect();

                if value.is_empty() {
                    ContactAttribute::query().filter(attribute).delete().await?;
                } else {
                    ContactAttribute::update_or_create(attribute, create!(ContactAttribute { value, .. })).await?;
                }
            }

            Ok(())
        })
        .await
    }

    async fn hand_over(&mut self, user_id: Option<u64>) -> laravel::Result<Exit> {
        update!(self.conversation {
            status: ConversationStatus::Open,
            unread: true,
            bots_paused_at: laravel::now(),
        })
        .await?;

        let mut problem = None;
        if let Some(user_id) = user_id {
            if checks::is_member(self.company.id, user_id).await? {
                assignments::assign(&mut self.conversation, Assignee::person(user_id), None).await?;
            } else {
                problem = Some("The person it should go to had left the team.".to_owned());
            }
        }

        Ok(Exit::End(SessionStatus::HandedOver, problem))
    }

    async fn start_other(&mut self, id: Option<i64>) -> laravel::Result<Exit> {
        let other = Chatbot::query()
            .filter(Chatbot::company_id.eq(self.company.id) & Chatbot::active.eq(true))
            .filter(Chatbot::id.is_in(id))
            .first()
            .await?;
        let version = match &other {
            Some(other) => live_version(other.id).await?,
            None => None,
        };
        let Some(version) = version else {
            return Ok(Exit::End(
                SessionStatus::Failed,
                Some("The bot to start was deleted or switched off.".to_owned()),
            ));
        };

        let steps_taken = self.session.steps_taken + 1;
        if steps_taken >= MAX_STEPS {
            return Ok(Exit::End(
                SessionStatus::Failed,
                Some(format!(
                    "The bots took {MAX_STEPS} steps without waiting for an answer."
                )),
            ));
        }
        update!(self.session { steps_taken }).await?;
        end(&mut self.session, SessionStatus::Finished, None).await?;
        start(&version, &self.contact, Some(&self.session)).await?;

        Ok(Exit::Wait(Next::Rest))
    }
}

/// On top of the call's own time limit, for a worker that is slow to save the answer.
const BUSY_SECONDS: i64 = 60;

fn failed(error: String) -> Exit {
    Exit::With {
        output: "failed".to_owned(),
        detail: None,
        error: Some(error),
    }
}

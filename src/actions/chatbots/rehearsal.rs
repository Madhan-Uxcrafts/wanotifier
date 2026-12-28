use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{checks, engine};
use crate::models::{Answer, Chatbot, Company, Flow, MessageContent, Person, Step, StepAction, TriggerOn};

/// A conversation with the draft that only exists in the tester's browser. Nothing is sent, saved or called.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rehearsal {
    pub person: Person,
    pub step: Option<String>,
    pub state: State,
    pub tries: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Ready,
    Waiting,
    Sleeping,
    Calling,
    Ended,
}

/// What the tester does.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Move {
    Start {
        text: String,
    },
    Answer {
        text: Option<String>,
        choice: Option<String>,
    },
    /// The pause ends, or nobody answers the question in time.
    SkipTime,
    /// How the other system would have answered, by attribute.
    CallAnswered {
        worked: bool,
        #[serde(default)]
        values: BTreeMap<String, String>,
    },
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Message {
        step: String,
        content: MessageContent,
    },
    Template {
        step: String,
        name: String,
        body: String,
    },
    /// Something that contacts don't see.
    Note {
        step: Option<String>,
        text: String,
    },
}

pub async fn play(chatbot: &Chatbot, rehearsal: Rehearsal, action: Move) -> laravel::Result<(Rehearsal, Vec<Event>)> {
    let company = Company::find_or_fail(chatbot.company_id).await?;
    let mut play = Play {
        flow: &chatbot.draft,
        company,
        now: rehearsal,
        events: Vec::new(),
    };
    play.act(action).await?;

    Ok((play.now, play.events))
}

struct Play<'a> {
    flow: &'a Flow,
    company: Company,
    now: Rehearsal,
    events: Vec<Event>,
}

impl<'a> Play<'a> {
    fn note(&mut self, text: impl Into<String>) {
        self.events.push(Event::Note {
            step: self.now.step.clone(),
            text: text.into(),
        });
    }

    fn say(&mut self, step: &Step, content: MessageContent) {
        self.events.push(Event::Message {
            step: step.key.clone(),
            content: self.now.person.fill_content(content).normalized(),
        });
    }

    fn end(&mut self, text: impl Into<String>) {
        self.note(text);
        self.now.state = State::Ended;
    }

    fn step(&self) -> Option<&'a Step> {
        self.flow.step(self.now.step.as_deref()?)
    }

    async fn act(&mut self, action: Move) -> laravel::Result<()> {
        if let Move::Start { text } = action {
            if self.flow.trigger.on != TriggerOn::OtherBots && self.flow.trigger.fit(Some(&text), true).is_none() {
                self.note("This message wouldn't start the bot, but the test goes on.");
            }
            self.now.step = self.flow.start.clone();
            if self.now.step.is_none() {
                self.end("The start isn't connected to a step yet.");
                return Ok(());
            }

            return self.walk().await;
        }

        let Some(step) = self.step() else {
            self.end("This step was removed. Start again.");
            return Ok(());
        };
        let output = match (action, self.now.state) {
            (Move::Answer { text, choice }, State::Waiting) => match self.hear(step, &Answer { text, choice }) {
                Some(output) => output,
                None => return Ok(()),
            },
            (Move::SkipTime, State::Waiting) => {
                self.note("Nobody answered in time.");
                "timeout".to_owned()
            }
            (Move::SkipTime, State::Sleeping) => "next".to_owned(),
            (Move::CallAnswered { worked: true, values }, State::Calling) => {
                for name in step.action.attributes() {
                    if let Some(value) = values.get(name) {
                        self.save(name, value.clone());
                    }
                }
                "success".to_owned()
            }
            (Move::CallAnswered { worked: false, .. }, State::Calling) => "failure".to_owned(),
            _ => return Ok(()),
        };

        if self.leave(step, &output) {
            self.walk().await?;
        }

        Ok(())
    }

    fn save(&mut self, name: &str, value: String) {
        if value.trim().is_empty() {
            self.now.person.attributes.remove(name);
            self.note(format!("Removes {name}."));
        } else {
            self.note(format!("Saves {name}: {value}"));
            self.now.person.attributes.insert(name.to_owned(), value);
        }
    }

    /// The output that the answer leads to, or `None` when the bot asks again.
    fn hear(&mut self, step: &Step, answer: &Answer) -> Option<String> {
        let StepAction::Question {
            content,
            answer: kind,
            attribute,
            retry_message,
            max_tries,
            ..
        } = &step.action
        else {
            self.end("This step changed. Start again.");
            return None;
        };

        let asked = self.now.person.fill_content(content.clone());
        if let Some(accepted) = kind.accept(&asked, answer) {
            if let Some(name) = attribute {
                self.save(name, accepted.value.clone());
            }
            self.now.person.last_answer = Some(accepted.value);

            return Some(accepted.output);
        }

        self.now.tries += 1;
        if self.now.tries >= *max_tries {
            self.note("The answer wasn't valid too many times.");
            return Some("invalid".to_owned());
        }
        self.say(step, MessageContent::text(retry_message));

        None
    }

    /// Goes to the next step, and returns whether there is one.
    fn leave(&mut self, step: &Step, output: &str) -> bool {
        self.now.tries = 0;
        let Some(next) = step.next(output) else {
            self.end("The conversation ends here.");
            return false;
        };
        self.now.step = Some(next.to_owned());

        true
    }

    async fn walk(&mut self) -> laravel::Result<()> {
        for _ in 0..engine::MAX_STEPS {
            let Some(step) = self.step() else {
                self.end("The conversation ends here.");
                return Ok(());
            };
            self.now.state = State::Ready;
            let Some(output) = self.take(step).await? else {
                return Ok(());
            };
            if !self.leave(step, output) {
                return Ok(());
            }
        }
        self.end(format!(
            "The bot took {} steps without waiting for an answer.",
            engine::MAX_STEPS
        ));

        Ok(())
    }

    /// Carries out a step, and returns the output it leaves by unless it waits or ends.
    async fn take(&mut self, step: &Step) -> laravel::Result<Option<&'static str>> {
        match &step.action {
            StepAction::Message { content } => {
                self.say(step, content.clone());

                Ok(Some("next"))
            }
            StepAction::Question { content, .. } => {
                self.say(step, content.clone());
                self.now.state = State::Waiting;

                Ok(None)
            }
            StepAction::Template {
                message_template_id,
                values,
            } => {
                let Some(template) = checks::template(self.company.id, *message_template_id).await? else {
                    self.end("Choose a template for this step first.");
                    return Ok(None);
                };
                let params: Vec<String> = values
                    .body_params
                    .iter()
                    .map(|value| self.now.person.fill(value))
                    .collect();
                self.events.push(Event::Template {
                    step: step.key.clone(),
                    body: template.render(&params),
                    name: template.name,
                });

                Ok(Some("next"))
            }
            StepAction::Tags { add, remove } => {
                let tags = &mut self.now.person.tags;
                tags.extend(add);
                tags.retain(|id| !remove.contains(id));
                self.note("Changes the contact's tags.");

                Ok(Some("next"))
            }
            StepAction::Lists { add, remove } => {
                let lists = &mut self.now.person.lists;
                lists.extend(add);
                lists.retain(|id| !remove.contains(id));
                self.note("Changes the contact's lists.");

                Ok(Some("next"))
            }
            StepAction::Attribute { name, value } => {
                let value = self.now.person.fill(value);
                self.save(name, value);

                Ok(Some("next"))
            }
            StepAction::Subscription { subscribed } => {
                self.now.person.subscribed = *subscribed;
                self.note(if *subscribed {
                    "Subscribes the contact."
                } else {
                    "Unsubscribes the contact."
                });

                Ok(Some("next"))
            }
            StepAction::Condition { all, rules } => {
                let now = laravel::now().in_tz(&self.company.timezone)?;
                let holds = self.now.person.meets(*all, rules, &now);
                self.note(if holds {
                    "The condition is true."
                } else {
                    "The condition isn't true."
                });

                Ok(Some(if holds { "match" } else { "otherwise" }))
            }
            StepAction::Wait { .. } => {
                self.note("Waits before it goes on.");
                self.now.state = State::Sleeping;

                Ok(None)
            }
            StepAction::Call { url, .. } => {
                self.note(format!(
                    "Would call {}. Choose how it answers.",
                    self.now.person.fill_url(url)
                ));
                self.now.state = State::Calling;

                Ok(None)
            }
            StepAction::HandOver { .. } => {
                self.end("Hands the conversation over to the team.");

                Ok(None)
            }
            StepAction::StartBot { .. } => {
                self.end("Goes on with another bot.");

                Ok(None)
            }
            StepAction::End => {
                self.end("The conversation ends here.");

                Ok(None)
            }
        }
    }
}

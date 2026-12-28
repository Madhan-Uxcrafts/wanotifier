use std::collections::BTreeMap;

use laravel::http::client;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::task;
use serde_json::{Map, Value};

use crate::actions::chatbots::checks::address_problem;
use crate::actions::triggers::find_text;
use crate::models::{CallMethod, Person, SavedField, StepAction};
use crate::services::webhooks;

/// More than any answer that is meant for a chat, and little enough to keep in memory.
const MAX_ANSWER: usize = 256 * 1024;

/// A call to another system, with the contact's details filled in.
pub struct Call {
    pub id: String,
    pub method: CallMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub fields: Vec<(String, String)>,
    pub timeout_seconds: i64,
    pub saves: Vec<SavedField>,
}

/// What came of it: the values to save by attribute, or why it failed.
pub type Outcome = Result<BTreeMap<String, String>, String>;

impl Call {
    pub fn prepare(id: String, action: &StepAction, person: &Person) -> Option<Call> {
        let StepAction::Call {
            method,
            url,
            headers,
            fields,
            timeout_seconds,
            saves,
        } = action
        else {
            return None;
        };
        let fill = |field: &crate::models::Field| (field.name.trim().to_owned(), person.fill(&field.value));

        Some(Call {
            id,
            method: *method,
            url: person.fill_url(url),
            headers: headers.iter().map(fill).collect(),
            fields: fields.iter().map(fill).collect(),
            timeout_seconds: (*timeout_seconds).clamp(1, 20),
            saves: saves.clone(),
        })
    }

    /// Makes the call once. Nothing about it is an error of ours, so every problem is an outcome.
    pub async fn make(&self) -> Outcome {
        if let Some(problem) = address_problem(&self.url) {
            return Err(problem.to_owned());
        }

        match task::timeout(self.timeout_seconds.seconds(), self.send()).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(error)) if webhooks::is_blocked(&error) => Err("The address is private or local.".to_owned()),
            Ok(Err(_)) => Err("The address didn't answer.".to_owned()),
            Err(_) => Err(format!(
                "The address took longer than {} seconds.",
                self.timeout_seconds
            )),
        }
    }

    async fn send(&self) -> laravel::Result<Outcome> {
        let request = match self.method {
            CallMethod::Get => client::get(&self.url).query(self.fields.clone()),
            CallMethod::Post => client::post(&self.url).json(self.body()),
            CallMethod::Put => client::put(&self.url).json(self.body()),
        };
        let response = webhooks::guarded(request, self.timeout_seconds.seconds())
            .headers(self.headers.clone())
            .header("x-request-id", &self.id)
            .accept_json()
            .stream()
            .await?;

        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Ok(Err(format!("The address answered with status {status}.")));
        }

        let mut answer = Vec::new();
        let mut chunks = response.chunks();
        while let Some(chunk) = chunks.try_next().await? {
            answer.extend_from_slice(&chunk);
            if answer.len() > MAX_ANSWER {
                return Ok(Err("The answer was too long.".to_owned()));
            }
        }

        Ok(self.saved(&answer))
    }

    fn body(&self) -> Value {
        let fields: Map<String, Value> = self
            .fields
            .iter()
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect();

        Value::Object(fields)
    }

    fn saved(&self, answer: &[u8]) -> Outcome {
        if self.saves.is_empty() {
            return Ok(BTreeMap::new());
        }
        let Ok(answer) = serde_json::from_slice::<Value>(answer) else {
            return Err("The answer wasn't JSON, so nothing could be saved.".to_owned());
        };

        Ok(self
            .saves
            .iter()
            .filter_map(|save| Some((save.attribute.clone(), find_text(&answer, Some(&save.path))?)))
            .collect())
    }
}

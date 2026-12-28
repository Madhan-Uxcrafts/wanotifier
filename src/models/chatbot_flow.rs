use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use laravel::db;
use laravel::time::{ZonedDateTime, civil};
use serde::{Deserialize, Serialize};

use crate::models::contact::{fill_in, required_details};
use crate::models::{Answer, Contact, MessageContent, TemplateValues};

const MAX_STEPS: usize = 200;
const MAX_TEXT: usize = 4096;
const MAX_CHOICE_ID: usize = 100;
/// WhatsApp lets a business write freely for this long after the contact's last message.
const REPLY_WINDOW: i64 = 24 * 60 * 60;
const DAY: i64 = 24 * 60 * 60;

/// Everything a chatbot does: what starts it, its steps, and how they are connected. A draft may be incomplete.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, db::Json)]
#[serde(default, deny_unknown_fields)]
pub struct Flow {
    pub trigger: FlowTrigger,
    pub trigger_position: Position,
    /// The key of the first step.
    pub start: Option<String>,
    pub steps: Vec<Step>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerOn {
    #[default]
    Words,
    AnyMessage,
    /// Only a step of another chatbot starts it.
    OtherBots,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WordMatch {
    #[default]
    Equals,
    StartsWith,
    Contains,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, db::Json)]
#[serde(default, deny_unknown_fields)]
pub struct FlowTrigger {
    pub on: TriggerOn,
    pub words: Vec<String>,
    #[serde(rename = "match")]
    pub word_match: WordMatch,
    /// Only for the first message that a contact ever sends.
    pub new_contacts_only: bool,
}

impl FlowTrigger {
    /// How well the message fits, or `None` when it doesn't start the bot. When several bots fit, the highest wins:
    /// equal words go before a start, a start before words anywhere, and those before any message. Then longer words
    /// win, and then a bot for new contacts only.
    pub fn fit(&self, words: Option<&str>, is_new_contact: bool) -> Option<(u8, usize, bool)> {
        if self.new_contacts_only && !is_new_contact {
            return None;
        }

        let (rank, length) = match self.on {
            TriggerOn::OtherBots => return None,
            TriggerOn::AnyMessage => (0, 0),
            TriggerOn::Words => {
                let text = words?.trim().to_lowercase();
                let length = self
                    .words
                    .iter()
                    .map(|word| word.trim().to_lowercase())
                    .filter(|word| !word.is_empty())
                    .filter(|word| match self.word_match {
                        WordMatch::Equals => text == *word,
                        WordMatch::StartsWith => text.starts_with(word),
                        WordMatch::Contains => text.contains(word),
                    })
                    .map(|word| word.chars().count())
                    .max()?;
                let rank = match self.word_match {
                    WordMatch::Equals => 3,
                    WordMatch::StartsWith => 2,
                    WordMatch::Contains => 1,
                };

                (rank, length)
            }
        };

        Some((rank, length, self.new_contacts_only))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// Names the step in paths, sessions and results. It stays the same for as long as the step exists.
    pub key: String,
    #[serde(default)]
    pub position: Position,
    pub action: StepAction,
    /// Where each output leads, as the key of the next step.
    #[serde(default)]
    pub paths: BTreeMap<String, String>,
}

/// What a step does. To add a kind of step, add it here with its `outputs`, and follow the compiler from there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum StepAction {
    Message {
        content: MessageContent,
    },
    Template {
        message_template_id: Option<i64>,
        #[serde(default)]
        values: TemplateValues,
    },
    Question {
        content: MessageContent,
        answer: AnswerKind,
        /// The contact attribute that keeps the answer.
        #[serde(default)]
        attribute: Option<String>,
        /// What to say when the answer isn't valid.
        #[serde(default)]
        retry_message: String,
        max_tries: i32,
        timeout_minutes: i64,
    },
    Tags {
        #[serde(default)]
        add: Vec<i64>,
        #[serde(default)]
        remove: Vec<i64>,
    },
    Lists {
        #[serde(default)]
        add: Vec<i64>,
        #[serde(default)]
        remove: Vec<i64>,
    },
    Attribute {
        name: String,
        /// Blank removes the attribute.
        value: String,
    },
    Wait {
        seconds: i64,
    },
    Call {
        method: CallMethod,
        url: String,
        #[serde(default)]
        headers: Vec<Field>,
        /// Sent as a JSON object, or after the address for `GET`.
        #[serde(default)]
        fields: Vec<Field>,
        timeout_seconds: i64,
        #[serde(default)]
        saves: Vec<SavedField>,
    },
    HandOver {
        /// Who gets the conversation, or `None` to leave it unassigned.
        user_id: Option<u64>,
    },
    Subscription {
        subscribed: bool,
    },
    StartBot {
        chatbot_id: Option<i64>,
    },
    Condition {
        /// Whether every rule has to be true, or only one.
        all: bool,
        rules: Vec<Rule>,
    },
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerKind {
    Text,
    Number,
    Email,
    Phone,
    Choice,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum CallMethod {
    Get,
    Post,
    Put,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub name: String,
    pub value: String,
}

/// Keeps a part of another system's answer, found by a path such as `order.status` or `items.0.name`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedField {
    pub path: String,
    pub attribute: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "snake_case", deny_unknown_fields)]
pub enum Rule {
    /// `detail` is `name`, `first_name`, `last_name`, `phone` or `email`.
    Contact {
        detail: String,
        is: Comparison,
        value: String,
    },
    Subscribed {
        subscribed: bool,
    },
    Tag {
        tag_id: Option<i64>,
        has: bool,
    },
    List {
        contact_list_id: Option<i64>,
        has: bool,
    },
    Attribute {
        name: String,
        is: Comparison,
        value: String,
    },
    LastAnswer {
        is: Comparison,
        value: String,
    },
    /// The company's own day and time. Days count from 1 for Monday, and times look like `09:30`. A span that ends
    /// before it starts goes on past midnight.
    Time {
        days: Vec<i8>,
        from: String,
        to: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Comparison {
    Equals,
    NotEquals,
    Contains,
    StartsWith,
    GreaterThan,
    LessThan,
    IsEmpty,
    IsNotEmpty,
}

/// One way out of a step.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub name: String,
    /// Without one that isn't required, the conversation ends there.
    pub required: bool,
    /// Whether the contact wrote just before it goes this way.
    pub answered: bool,
}

impl Output {
    fn required(name: &str) -> Output {
        Output {
            name: name.to_owned(),
            required: true,
            answered: false,
        }
    }

    fn optional(name: &str) -> Output {
        Output {
            required: false,
            ..Output::required(name)
        }
    }

    fn after_answer(self) -> Output {
        Output { answered: true, ..self }
    }
}

impl StepAction {
    pub fn kind(&self) -> &'static str {
        match self {
            StepAction::Message { .. } => "message",
            StepAction::Template { .. } => "template",
            StepAction::Question { .. } => "question",
            StepAction::Tags { .. } => "tags",
            StepAction::Lists { .. } => "lists",
            StepAction::Attribute { .. } => "attribute",
            StepAction::Wait { .. } => "wait",
            StepAction::Call { .. } => "call",
            StepAction::HandOver { .. } => "hand_over",
            StepAction::Subscription { .. } => "subscription",
            StepAction::StartBot { .. } => "start_bot",
            StepAction::Condition { .. } => "condition",
            StepAction::End => "end",
        }
    }

    pub fn outputs(&self) -> Vec<Output> {
        match self {
            StepAction::Message { .. } | StepAction::Template { .. } => {
                vec![Output::required("next"), Output::optional("failed")]
            }
            StepAction::Question { content, answer, .. } => {
                let mut outputs = Vec::new();
                if *answer == AnswerKind::Choice {
                    outputs.extend(
                        choices(content)
                            .iter()
                            .map(|(id, _)| Output::optional(&format!("choice:{id}")).after_answer()),
                    );
                }
                outputs.push(Output::required("answered").after_answer());
                outputs.push(Output::optional("invalid").after_answer());
                outputs.push(Output::optional("timeout"));
                outputs
            }
            StepAction::Tags { .. }
            | StepAction::Lists { .. }
            | StepAction::Attribute { .. }
            | StepAction::Wait { .. }
            | StepAction::Subscription { .. } => vec![Output::required("next")],
            StepAction::Call { .. } => vec![Output::required("success"), Output::required("failure")],
            StepAction::Condition { .. } => vec![Output::required("match"), Output::required("otherwise")],
            StepAction::HandOver { .. } | StepAction::StartBot { .. } | StepAction::End => Vec::new(),
        }
    }

    /// The texts that contact details are filled into.
    pub fn texts(&self) -> Vec<&str> {
        match self {
            StepAction::Message { content } => content_texts(content),
            StepAction::Question {
                content, retry_message, ..
            } => {
                let mut texts = content_texts(content);
                texts.push(retry_message);
                texts
            }
            StepAction::Template { values, .. } => values
                .body_params
                .iter()
                .chain(&values.button_params)
                .map(String::as_str)
                .collect(),
            StepAction::Attribute { value, .. } => vec![value],
            StepAction::Call {
                url, headers, fields, ..
            } => headers
                .iter()
                .chain(fields)
                .map(|field| field.value.as_str())
                .chain([url.as_str()])
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The contact attributes that the step may set.
    pub fn attributes(&self) -> Vec<&str> {
        match self {
            StepAction::Question {
                attribute: Some(attribute),
                ..
            } => vec![attribute],
            StepAction::Attribute { name, .. } => vec![name],
            StepAction::Call { saves, .. } => saves.iter().map(|save| save.attribute.as_str()).collect(),
            _ => Vec::new(),
        }
    }
}

impl Step {
    /// The outputs that lead somewhere, with the next step's key.
    pub fn exits(&self) -> impl Iterator<Item = (Output, &str)> {
        self.action
            .outputs()
            .into_iter()
            .filter_map(|output| Some((output.clone(), self.paths.get(&output.name)?.as_str())))
    }

    /// The key of the step that an output leads to. Choices without a path of their own share the general one.
    pub fn next(&self, output: &str) -> Option<&str> {
        let shared = || {
            output
                .starts_with("choice:")
                .then(|| self.paths.get("answered"))
                .flatten()
        };

        self.paths.get(output).or_else(shared).map(String::as_str)
    }

    /// The required outputs that lead nowhere. A question doesn't need its general path once every choice has its own.
    pub fn open_ends(&self) -> Vec<String> {
        let outputs = self.action.outputs();
        let mut choices = outputs
            .iter()
            .filter(|output| output.name.starts_with("choice:"))
            .peekable();
        let is_covered = choices.peek().is_some() && choices.all(|output| self.paths.contains_key(&output.name));

        outputs
            .into_iter()
            .filter(|output| output.required && !self.paths.contains_key(&output.name))
            .filter(|output| !(output.name == "answered" && is_covered))
            .map(|output| output.name)
            .collect()
    }
}

impl Flow {
    /// Reads a flow strictly, and explains what is wrong with one that the editor could not have made.
    pub fn read(value: serde_json::Value) -> Result<Flow, String> {
        let mut flow: Flow = serde_json::from_value(value).map_err(|error| error.to_string())?;
        flow.tidy();
        flow.check_limits()?;

        Ok(flow)
    }

    pub fn step(&self, key: &str) -> Option<&Step> {
        self.steps.iter().find(|step| step.key == key)
    }

    /// Fills in button IDs, and drops paths that no longer start or end anywhere.
    fn tidy(&mut self) {
        let keys: HashSet<String> = self.steps.iter().map(|step| step.key.clone()).collect();
        self.start = self.start.take().filter(|start| keys.contains(start));

        for step in &mut self.steps {
            if let StepAction::Message { content } | StepAction::Question { content, .. } = &mut step.action
                && matches!(content, MessageContent::Buttons { .. } | MessageContent::List { .. })
            {
                *content = with_choice_ids(content.clone());
            }

            let outputs: HashSet<String> = step.action.outputs().into_iter().map(|output| output.name).collect();
            step.paths
                .retain(|output, target| outputs.contains(output) && keys.contains(target));
        }
    }

    fn check_limits(&self) -> Result<(), String> {
        let ensure = |holds: bool, problem: &str| if holds { Ok(()) } else { Err(problem.to_owned()) };
        let short = |text: &str, max: usize| text.chars().count() <= max;

        ensure(
            self.steps.len() <= MAX_STEPS,
            &format!("A chatbot can have at most {MAX_STEPS} steps."),
        )?;
        ensure(
            self.trigger.words.len() <= 50 && self.trigger.words.iter().all(|word| short(word, 100)),
            "Use at most 50 words to start the bot, of at most 100 characters each.",
        )?;

        let mut keys = HashSet::new();
        for step in &self.steps {
            let is_key = (1..=40).contains(&step.key.len())
                && step
                    .key
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_'));
            ensure(is_key, "A step has a key that isn't valid.")?;
            ensure(keys.insert(&step.key), "Two steps have the same key.")?;
            ensure(
                step.position.x.is_finite() && step.position.y.is_finite(),
                "A step has a position that isn't valid.",
            )?;
            ensure(
                step.action.texts().iter().all(|text| short(text, MAX_TEXT)),
                &format!("A text is longer than {MAX_TEXT} characters."),
            )?;
            ensure(
                step.action.attributes().iter().all(|name| short(name, 50)),
                "An attribute's name is longer than 50 characters.",
            )?;

            match &step.action {
                StepAction::Message { content } | StepAction::Question { content, .. } => {
                    let choices = choices(content);
                    ensure(choices.len() <= 100, "A message has too many choices.")?;
                    ensure(
                        choices.iter().all(|(id, _)| id.len() <= MAX_CHOICE_ID),
                        "The ID of a button or option is too long.",
                    )?;
                }
                StepAction::Tags { add, remove } | StepAction::Lists { add, remove } => {
                    ensure(add.len() + remove.len() <= 50, "A step changes too many tags or lists.")?;
                }
                StepAction::Call {
                    headers, fields, saves, ..
                } => {
                    ensure(
                        headers.len() <= 20 && fields.len() <= 50 && saves.len() <= 50,
                        "A call to another system has too many fields.",
                    )?;
                    ensure(
                        headers.iter().chain(fields).all(|field| short(&field.name, 200))
                            && saves.iter().all(|save| short(&save.path, 200)),
                        "The name of a field is longer than 200 characters.",
                    )?;
                }
                StepAction::Template { values, .. } => ensure(
                    values.body_params.len() <= 50 && values.button_params.len() <= 10,
                    "A template has too many values.",
                )?,
                StepAction::Condition { rules, .. } => {
                    ensure(rules.len() <= 20, "A condition can have at most 20 rules.")?;
                }
                _ => {}
            }
        }

        Ok(())
    }

    pub fn reachable(&self) -> HashSet<&str> {
        self.reachable_by(|_| true)
    }

    /// The chatbots that this one starts without the contact writing in between.
    pub fn starts_unanswered(&self) -> Vec<i64> {
        let reached = self.reachable_by(|output| !output.answered);

        self.steps
            .iter()
            .filter(|step| reached.contains(step.key.as_str()))
            .filter_map(|step| match step.action {
                StepAction::StartBot { chatbot_id } => chatbot_id,
                _ => None,
            })
            .collect()
    }

    fn reachable_by(&self, follow: impl Fn(&Output) -> bool) -> HashSet<&str> {
        let mut reached = HashSet::new();
        let mut open: Vec<&str> = self.start.as_deref().into_iter().collect();

        while let Some(key) = open.pop() {
            if let Some(step) = self.step(key)
                && reached.insert(step.key.as_str())
            {
                open.extend(step.exits().filter(|(output, _)| follow(output)).map(|(_, next)| next));
            }
        }

        reached
    }

    /// The steps on a circle that the bot could follow for ever without the contact writing. A question that nobody
    /// answers doesn't break a circle.
    pub fn endless_loops(&self) -> Vec<&str> {
        let next: HashMap<&str, Vec<&str>> = self
            .steps
            .iter()
            .map(|step| {
                let exits = step.exits().filter(|(output, _)| !output.answered);
                (step.key.as_str(), exits.map(|(_, next)| next).collect())
            })
            .collect();
        let comes_back = |start: &str| {
            let mut seen = HashSet::new();
            let mut open = next[start].clone();
            while let Some(key) = open.pop() {
                if key == start {
                    return true;
                }
                if seen.insert(key) {
                    open.extend(next.get(key).into_iter().flatten());
                }
            }

            false
        };

        self.steps
            .iter()
            .map(|step| step.key.as_str())
            .filter(|key| comes_back(key))
            .collect()
    }

    /// The steps that write freely although WhatsApp's reply window may have closed on the way to them. Only for flows
    /// without `endless_loops`.
    pub fn too_late(&self) -> Vec<&str> {
        let reached = self.reachable();
        let mut silence: HashMap<&str, i64> = self.start.as_deref().map(|start| (start, 0)).into_iter().collect();
        for step in self.steps.iter().filter(|step| reached.contains(step.key.as_str())) {
            silence.extend(
                step.exits()
                    .filter(|(output, _)| output.answered)
                    .map(|(_, next)| (next, 0)),
            );
        }

        // Without circles, the longest way passes each step at most once...
        for _ in 0..self.steps.len() {
            for step in &self.steps {
                let Some(before) = silence.get(step.key.as_str()).copied() else {
                    continue;
                };
                for (output, next) in step.exits().filter(|(output, _)| !output.answered) {
                    let after = before + step.action.silence(&output);
                    let longest = silence.entry(next).or_insert(after);
                    *longest = (*longest).max(after);
                }
            }
        }

        self.steps
            .iter()
            .filter(|step| matches!(step.action, StepAction::Message { .. } | StepAction::Question { .. }))
            .filter(|step| silence.get(step.key.as_str()).is_some_and(|time| *time >= REPLY_WINDOW))
            .map(|step| step.key.as_str())
            .collect()
    }
}

impl StepAction {
    /// How long the contact has been silent, in seconds, when the step is left this way.
    fn silence(&self, output: &Output) -> i64 {
        match self {
            StepAction::Wait { seconds } => (*seconds).clamp(0, 365 * DAY),
            StepAction::Question { timeout_minutes, .. } if output.name == "timeout" => {
                (*timeout_minutes).clamp(0, 365 * 24 * 60) * 60
            }
            _ => 0,
        }
    }
}

/// What a flow may know about a contact. The test chat uses one that isn't in the database.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub name: String,
    pub first_name: String,
    pub last_name: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub subscribed: bool,
    pub tags: BTreeSet<i64>,
    pub lists: BTreeSet<i64>,
    pub attributes: BTreeMap<String, String>,
    pub last_answer: Option<String>,
}

impl Person {
    pub async fn of(contact: &Contact, last_answer: Option<String>) -> laravel::Result<Person> {
        let mut contact = contact.clone();
        contact
            .load((Contact::tags, Contact::contact_lists, Contact::custom_attributes))
            .await?;

        Ok(Person {
            first_name: contact.first_name().to_owned(),
            tags: contact.tags.iter().map(|tag| tag.id).collect(),
            lists: contact.contact_lists.iter().map(|list| list.id).collect(),
            attributes: contact
                .custom_attributes
                .iter()
                .map(|attribute| (attribute.name.clone(), attribute.value.clone()))
                .collect(),
            name: contact.name,
            last_name: contact.last_name,
            phone: contact.phone,
            email: contact.email,
            subscribed: contact.subscribed,
            last_answer,
        })
    }

    fn detail(&self, name: &str) -> Option<&str> {
        match name {
            "name" => Some(self.name.as_str()),
            "first_name" => Some(self.first_name.as_str()),
            "last_name" => self.last_name.as_deref(),
            "phone" => self.phone.as_deref(),
            "email" => self.email.as_deref(),
            _ => None,
        }
    }

    /// Fills in the same `{details}` as `Contact::personalize`.
    pub fn fill(&self, text: &str) -> String {
        fill_in(text, |name| self.value(name))
    }

    /// Fills in details so that each stays one part of the address, whatever it contains.
    pub fn fill_url(&self, url: &str) -> String {
        fill_in(url, |name| self.value(name).map(|value| encoded(&value)))
    }

    fn value(&self, name: &str) -> Option<String> {
        let value = if Contact::DETAILS.contains(&name) {
            self.detail(name)
        } else {
            self.attributes.get(name).map(String::as_str)
        };

        value
            .map(|value| value.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|value| !value.is_empty())
    }

    pub fn fill_content(&self, mut content: MessageContent) -> MessageContent {
        for text in content_texts_mut(&mut content) {
            *text = self.fill(text);
        }

        content
    }

    pub fn meets(&self, all: bool, rules: &[Rule], now: &ZonedDateTime) -> bool {
        if all {
            rules.iter().all(|rule| self.meets_rule(rule, now))
        } else {
            rules.iter().any(|rule| self.meets_rule(rule, now))
        }
    }

    fn meets_rule(&self, rule: &Rule, now: &ZonedDateTime) -> bool {
        match rule {
            Rule::Contact { detail, is, value } => is.holds(self.detail(detail), value),
            Rule::Subscribed { subscribed } => self.subscribed == *subscribed,
            Rule::Tag { tag_id, has } => tag_id.is_some_and(|id| self.tags.contains(&id) == *has),
            Rule::List { contact_list_id, has } => contact_list_id.is_some_and(|id| self.lists.contains(&id) == *has),
            Rule::Attribute { name, is, value } => is.holds(self.attributes.get(name).map(String::as_str), value),
            Rule::LastAnswer { is, value } => is.holds(self.last_answer.as_deref(), value),
            Rule::Time { days, from, to } => {
                let (Some(from), Some(to)) = (time_of_day(from), time_of_day(to)) else {
                    return false;
                };
                let (time, today) = (now.time(), now.weekday().to_monday_one_offset());
                let yesterday = if today == 1 { 7 } else { today - 1 };

                if from < to {
                    days.contains(&today) && time >= from && time < to
                } else {
                    days.contains(&today) && time >= from || days.contains(&yesterday) && time < to
                }
            }
        }
    }
}

impl Comparison {
    pub fn needs_value(self) -> bool {
        !matches!(self, Comparison::IsEmpty | Comparison::IsNotEmpty)
    }

    pub fn needs_number(self) -> bool {
        matches!(self, Comparison::GreaterThan | Comparison::LessThan)
    }

    /// Ignores case and spaces around the words.
    fn holds(self, actual: Option<&str>, value: &str) -> bool {
        let actual = actual.unwrap_or_default().trim().to_lowercase();
        let value = value.trim().to_lowercase();
        let numbers = || Some((number(&actual)?, number(&value)?));

        match self {
            Comparison::Equals => {
                actual == value || numbers().is_some_and(|(actual, value)| (actual - value).abs() < f64::EPSILON)
            }
            Comparison::NotEquals => !Comparison::Equals.holds(Some(&actual), &value),
            Comparison::Contains => actual.contains(&value),
            Comparison::StartsWith => actual.starts_with(&value),
            Comparison::GreaterThan => numbers().is_some_and(|(actual, value)| actual > value),
            Comparison::LessThan => numbers().is_some_and(|(actual, value)| actual < value),
            Comparison::IsEmpty => actual.is_empty(),
            Comparison::IsNotEmpty => !actual.is_empty(),
        }
    }
}

/// A valid answer as it is saved, and the output that it leads to.
#[derive(Clone, Debug, PartialEq)]
pub struct Accepted {
    pub value: String,
    pub output: String,
}

impl AnswerKind {
    /// Checks an answer to a question that was asked with `content`.
    pub fn accept(self, content: &MessageContent, answer: &Answer) -> Option<Accepted> {
        if self == AnswerKind::Choice {
            let choices = choices(content);
            let (id, title) = match (&answer.choice, &answer.text) {
                (Some(chosen), _) => choices.into_iter().find(|(id, _)| id == chosen)?,
                (None, Some(text)) => {
                    let text = text.trim().to_lowercase();
                    choices
                        .into_iter()
                        .find(|(_, title)| title.trim().to_lowercase() == text)?
                }
                (None, None) => return None,
            };

            return Some(Accepted {
                value: title.to_owned(),
                output: format!("choice:{id}"),
            });
        }

        let text = answer.text.as_deref()?.trim();
        let value = match self {
            AnswerKind::Text | AnswerKind::Choice => (!text.is_empty()).then(|| text.to_owned()),
            AnswerKind::Number => {
                let digits = text.replace([',', ' '], "");
                number(&digits).map(|_| digits)
            }
            AnswerKind::Email => is_email(text).then(|| text.to_lowercase()),
            AnswerKind::Phone => {
                let is_written_as_phone = text
                    .chars()
                    .all(|character| character.is_ascii_digit() || " +-().".contains(character));
                let phone = Contact::normalize_phone(text);

                (is_written_as_phone && Contact::PHONE_DIGITS.contains(&phone.len())).then_some(phone)
            }
        }?;

        Some(Accepted {
            value,
            output: "answered".to_owned(),
        })
    }
}

/// The ID and text of each button or list option.
pub(crate) fn choices(content: &MessageContent) -> Vec<(&str, &str)> {
    match content {
        MessageContent::Buttons { buttons, .. } => buttons
            .iter()
            .map(|button| (button.id.as_str(), button.title.as_str()))
            .collect(),
        MessageContent::List { sections, .. } => sections
            .iter()
            .flat_map(|section| &section.rows)
            .map(|row| (row.id.as_str(), row.title.as_str()))
            .collect(),
        _ => Vec::new(),
    }
}

/// Changes the ID of every button or list option.
pub(crate) fn map_choice_ids(mut content: MessageContent, change: impl Fn(&str) -> String) -> MessageContent {
    match &mut content {
        MessageContent::Buttons { buttons, .. } => {
            for button in buttons {
                button.id = change(&button.id);
            }
        }
        MessageContent::List { sections, .. } => {
            for row in sections.iter_mut().flat_map(|section| &mut section.rows) {
                row.id = change(&row.id);
            }
        }
        _ => {}
    }

    content
}

/// Gives new buttons and options an ID, but leaves the texts as they were typed.
fn with_choice_ids(content: MessageContent) -> MessageContent {
    let named = content.clone().normalized();
    let ids: Vec<String> = choices(&named).into_iter().map(|(id, _)| id.to_owned()).collect();
    let next = std::cell::Cell::new(0);

    map_choice_ids(content, |_| {
        let index = next.replace(next.get() + 1);
        ids[index].clone()
    })
}

fn content_texts(content: &MessageContent) -> Vec<&str> {
    match content {
        MessageContent::Text { body } | MessageContent::LocationRequest { body } => vec![body],
        MessageContent::Image { caption, .. }
        | MessageContent::Video { caption, .. }
        | MessageContent::Document { caption, .. } => caption.iter().map(String::as_str).collect(),
        MessageContent::Audio { .. } => Vec::new(),
        MessageContent::Buttons {
            header, body, footer, ..
        }
        | MessageContent::List {
            header, body, footer, ..
        }
        | MessageContent::UrlButton {
            header, body, footer, ..
        } => header.iter().chain([body]).chain(footer).map(String::as_str).collect(),
    }
}

fn content_texts_mut(content: &mut MessageContent) -> Vec<&mut String> {
    match content {
        MessageContent::Text { body } | MessageContent::LocationRequest { body } => vec![body],
        MessageContent::Image { caption, .. }
        | MessageContent::Video { caption, .. }
        | MessageContent::Document { caption, .. } => caption.iter_mut().collect(),
        MessageContent::Audio { .. } => Vec::new(),
        MessageContent::Buttons {
            header, body, footer, ..
        }
        | MessageContent::List {
            header, body, footer, ..
        }
        | MessageContent::UrlButton {
            header, body, footer, ..
        } => header.iter_mut().chain([body]).chain(footer).collect(),
    }
}

/// The details that a text uses without saying what to write for contacts who lack them.
pub(crate) fn details_needed(text: &str) -> impl Iterator<Item = &str> {
    required_details(text)
}

/// Reads a time such as `09:30`.
pub(crate) fn time_of_day(text: &str) -> Option<civil::Time> {
    let (hour, minute) = text.split_once(':')?;

    civil::Time::new(hour.parse().ok()?, minute.parse().ok()?, 0, 0).ok()
}

pub(crate) fn number(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|number: &f64| number.is_finite())
}

fn encoded(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn is_email(text: &str) -> bool {
    let Some((name, domain)) = text.split_once('@') else {
        return false;
    };

    text.len() <= 254
        && !name.is_empty()
        && !text.contains(|character: char| character.is_whitespace() || ",;<>\"".contains(character))
        && !domain.contains('@')
        && domain.contains('.')
        && domain.split('.').all(|label| !label.is_empty())
}

/// Something of the company that a flow points to by ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reference {
    Tag(i64),
    List(i64),
    Template(i64),
    Chatbot(i64),
    File(i64),
    User(i64),
}

impl Flow {
    /// Points everything to what `find` returns. What it doesn't find is left out.
    pub fn map_references(&mut self, mut find: impl FnMut(Reference) -> Option<i64>) {
        for step in &mut self.steps {
            match &mut step.action {
                StepAction::Message { content } | StepAction::Question { content, .. } => {
                    if let MessageContent::Image { media_id, .. }
                    | MessageContent::Video { media_id, .. }
                    | MessageContent::Audio { media_id }
                    | MessageContent::Document { media_id, .. } = content
                        && *media_id != 0
                    {
                        *media_id = find(Reference::File(*media_id)).unwrap_or_default();
                    }
                }
                StepAction::Template {
                    message_template_id,
                    values,
                } => {
                    *message_template_id = message_template_id.and_then(|id| find(Reference::Template(id)));
                    values.header_media_id = values.header_media_id.and_then(|id| find(Reference::File(id)));
                }
                StepAction::Tags { add, remove } => {
                    for ids in [add, remove] {
                        *ids = ids.iter().filter_map(|id| find(Reference::Tag(*id))).collect();
                    }
                }
                StepAction::Lists { add, remove } => {
                    for ids in [add, remove] {
                        *ids = ids.iter().filter_map(|id| find(Reference::List(*id))).collect();
                    }
                }
                StepAction::HandOver { user_id } => {
                    *user_id = user_id
                        .and_then(|id| find(Reference::User(i64::try_from(id).ok()?)))
                        .and_then(|id| u64::try_from(id).ok());
                }
                StepAction::StartBot { chatbot_id } => {
                    *chatbot_id = chatbot_id.and_then(|id| find(Reference::Chatbot(id)));
                }
                StepAction::Condition { rules, .. } => {
                    for rule in rules {
                        match rule {
                            Rule::Tag { tag_id, .. } => *tag_id = tag_id.and_then(|id| find(Reference::Tag(id))),
                            Rule::List { contact_list_id, .. } => {
                                *contact_list_id = contact_list_id.and_then(|id| find(Reference::List(id)));
                            }
                            _ => {}
                        }
                    }
                }
                StepAction::Attribute { .. }
                | StepAction::Wait { .. }
                | StepAction::Call { .. }
                | StepAction::Subscription { .. }
                | StepAction::End => {}
            }
        }
    }

    pub fn references(&self) -> HashSet<Reference> {
        let mut found = HashSet::new();
        self.clone().map_references(|reference| {
            found.insert(reference);
            None
        });

        found
    }
}

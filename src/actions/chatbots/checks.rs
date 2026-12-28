use std::collections::HashSet;

use laravel::validation::InvalidInput;
use serde::Serialize;

use crate::actions::templates;
use crate::models::chatbot_flow::{choices, details_needed, number, time_of_day};
use crate::models::{
    AnswerKind, Chatbot, Company, Contact, ContactAttribute, ContactList, Flow, MessageTemplate, Rule, Step,
    StepAction, Tag, TemplateStatus, TriggerOn, User,
};
use crate::services::webhooks;

const MAX_WAIT: i64 = 30 * 24 * 60 * 60;
const MAX_QUESTION_MINUTES: i64 = 7 * 24 * 60;
const MAX_CALL_SECONDS: i64 = 20;

/// Something that keeps a draft from being published.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Issue {
    /// The step it is about, or `None` for what starts the bot.
    pub step: Option<String>,
    pub message: String,
}

/// Everything that is missing, unreachable or can't work. Looks up templates, tags, lists, files, people and other bots
/// only in the bot's own company.
pub async fn issues(chatbot: &Chatbot, flow: &Flow) -> laravel::Result<Vec<Issue>> {
    let mut issues = Vec::new();
    let mut add = |step: Option<&str>, message: String| {
        issues.push(Issue {
            step: step.map(str::to_owned),
            message,
        });
    };

    if flow.trigger.on == TriggerOn::Words && flow.trigger.words.iter().all(|word| word.trim().is_empty()) {
        add(None, "Add at least one word that starts the bot.".to_owned());
    }
    if flow.start.is_none() {
        add(None, "Connect the start to a first step.".to_owned());
    }

    let mut known: HashSet<String> = ContactAttribute::names_for(chatbot.company_id)
        .await?
        .into_iter()
        .collect();
    known.extend(Contact::DETAILS.map(str::to_owned));
    known.extend(
        flow.steps
            .iter()
            .flat_map(|step| step.action.attributes())
            .map(str::to_owned),
    );

    for step in &flow.steps {
        for message in Box::pin(step_problems(chatbot, step)).await? {
            add(Some(&step.key), message);
        }

        let unknown: Option<&str> = step
            .action
            .texts()
            .into_iter()
            .flat_map(details_needed)
            .find(|name| !known.contains(*name));
        if let Some(name) = unknown {
            add(
                Some(&step.key),
                format!("No contact has a detail called “{name}”, and no step saves one."),
            );
        }

        for output in step.open_ends() {
            add(Some(&step.key), open_end(&output).to_owned());
        }
    }

    let reachable = flow.reachable();
    for step in flow.steps.iter().filter(|step| !reachable.contains(step.key.as_str())) {
        add(Some(&step.key), "Nothing leads to this step.".to_owned());
    }

    let loops = flow.endless_loops();
    for key in &loops {
        add(
            Some(key),
            "This goes round in a circle without waiting for an answer. Add a question to the circle.".to_owned(),
        );
    }
    if loops.is_empty() {
        for key in flow.too_late() {
            add(
                Some(key),
                "24 hours can pass before this step, and WhatsApp only allows a template then.".to_owned(),
            );
        }
        if let Some(name) = circle_of_bots(chatbot, flow).await? {
            add(
                None,
                format!("This bot and “{name}” start each other without waiting for an answer."),
            );
        }
    }

    Ok(issues)
}

fn open_end(output: &str) -> &'static str {
    match output {
        "answered" => "Connect what happens after an answer.",
        "success" => "Connect what happens when the call works.",
        "failure" => "Connect what happens when the call fails.",
        "match" => "Connect what happens when the condition is true.",
        "otherwise" => "Connect what happens otherwise.",
        _ => "Connect this to a next step, or to an end.",
    }
}

async fn step_problems(chatbot: &Chatbot, step: &Step) -> laravel::Result<Vec<String>> {
    let company_id = chatbot.company_id;
    let mut problems = Vec::new();

    match &step.action {
        StepAction::Message { content } => {
            problems.extend(messages(content.validate(company_id, "content").await)?);
        }
        StepAction::Question {
            content,
            answer,
            attribute,
            retry_message,
            max_tries,
            timeout_minutes,
        } => {
            problems.extend(messages(content.validate(company_id, "content").await)?);
            if *answer == AnswerKind::Choice && choices(content).is_empty() {
                problems.push("To let people choose, ask with reply buttons or a list of options.".to_owned());
            }
            if let Some(name) = attribute {
                problems.extend(attribute_problem(name));
            }
            if retry_message.trim().is_empty() {
                problems.push("Write what to say when an answer isn't valid.".to_owned());
            }
            if !(1..=10).contains(max_tries) {
                problems.push("Allow between 1 and 10 tries.".to_owned());
            }
            if !(1..=MAX_QUESTION_MINUTES).contains(timeout_minutes) {
                problems.push("Wait for an answer between 1 minute and 7 days.".to_owned());
            }
        }
        StepAction::Template {
            message_template_id,
            values,
        } => match template(company_id, *message_template_id).await? {
            Some(template) if template.status == TemplateStatus::Approved => {
                problems.extend(messages(templates::check_values(&template, values).await)?);
            }
            Some(_) => problems.push("WhatsApp hasn't approved this template.".to_owned()),
            None => problems.push("Choose a template.".to_owned()),
        },
        StepAction::Tags { add, remove } => {
            let ids = distinct(add.iter().chain(remove));
            if ids.is_empty() {
                problems.push("Choose a tag to add or remove.".to_owned());
            } else if Tag::ids_in(company_id, &ids).await?.len() < ids.len() {
                problems.push("One of the tags was deleted.".to_owned());
            }
        }
        StepAction::Lists { add, remove } => {
            let ids = distinct(add.iter().chain(remove));
            if ids.is_empty() {
                problems.push("Choose a list to add to or remove from.".to_owned());
            } else if ContactList::ids_in(company_id, &ids).await?.len() < ids.len() {
                problems.push("One of the lists was deleted.".to_owned());
            }
        }
        StepAction::Attribute { name, .. } => problems.extend(attribute_problem(name)),
        StepAction::Wait { seconds } => {
            if !(1..=MAX_WAIT).contains(seconds) {
                problems.push("Wait between 1 second and 30 days.".to_owned());
            }
        }
        StepAction::Call {
            url,
            headers,
            fields,
            timeout_seconds,
            saves,
            ..
        } => {
            problems.extend(address_problem(url).map(str::to_owned));
            if headers.iter().any(|header| !is_header(&header.name, &header.value)) {
                problems.push("Fill in every header with a name and value that can be sent.".to_owned());
            }
            if fields.iter().any(|field| field.name.trim().is_empty()) {
                problems.push("Give every field to send a name.".to_owned());
            }
            if !(1..=MAX_CALL_SECONDS).contains(timeout_seconds) {
                problems.push(format!(
                    "Wait for the other system between 1 and {MAX_CALL_SECONDS} seconds."
                ));
            }
            for save in saves {
                if save.path.trim().is_empty() {
                    problems.push("Say which field of the answer to save.".to_owned());
                }
                problems.extend(attribute_problem(&save.attribute));
            }
        }
        StepAction::HandOver { user_id: Some(id) } => {
            if !is_member(company_id, *id).await? {
                problems.push("The person this goes to is no longer in the team.".to_owned());
            }
        }
        StepAction::StartBot { chatbot_id } => {
            problems.extend(start_problem(chatbot, *chatbot_id).await?);
        }
        StepAction::Condition { rules, .. } => {
            if rules.is_empty() {
                problems.push("Add a rule to the condition.".to_owned());
            }
            for rule in rules {
                problems.extend(rule_problem(company_id, rule).await?);
            }
        }
        StepAction::HandOver { user_id: None } | StepAction::Subscription { .. } | StepAction::End => {}
    }

    problems.dedup();
    Ok(problems)
}

/// The messages of invalid input, while any other error stays an error.
pub(super) fn messages(result: laravel::Result<()>) -> laravel::Result<Vec<String>> {
    let Err(error) = result else {
        return Ok(Vec::new());
    };

    match error.downcast_ref::<InvalidInput>() {
        Some(invalid) => Ok(invalid.errors().values().flatten().cloned().collect()),
        None => Err(error),
    }
}

pub(super) async fn template(company_id: i64, id: Option<i64>) -> laravel::Result<Option<MessageTemplate>> {
    let Some(id) = id else {
        return Ok(None);
    };

    MessageTemplate::first_where(MessageTemplate::company_id.eq(company_id) & MessageTemplate::id.eq(id)).await
}

pub(super) async fn is_member(company_id: i64, user_id: u64) -> laravel::Result<bool> {
    Company::find_or_fail(company_id)
        .await?
        .users()
        .query()
        .filter(User::id.eq(user_id))
        .exists()
        .await
}

/// Why an address can't be called. Only the part after the host may hold contact details, so that nothing a contact
/// writes can change where a request goes.
pub(super) fn address_problem(url: &str) -> Option<&'static str> {
    let host_end = url
        .find("://")
        .map(|scheme| scheme + 3)
        .and_then(|start| url[start..].find(['/', '?', '#']).map(|length| start + length))
        .unwrap_or(url.len());
    if url[..host_end].contains(['{', '}']) {
        return Some("Contact details can only be used after the address's host name.");
    }

    webhooks::url_error(&url.replace(['{', '}', '|'], "_"))
}

fn is_header(name: &str, value: &str) -> bool {
    const RESERVED: [&str; 5] = [
        "host",
        "content-length",
        "transfer-encoding",
        "connection",
        "content-type",
    ];

    !name.is_empty()
        && !value.trim().is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        && !RESERVED.contains(&name.to_lowercase().as_str())
        && value
            .chars()
            .all(|character| character.is_ascii() && !character.is_control())
}

fn attribute_problem(name: &str) -> Option<String> {
    if !ContactAttribute::is_valid_name(name) {
        return Some("Name attributes with small letters, digits and underscores only.".to_owned());
    }

    Contact::DETAILS
        .contains(&name)
        .then(|| format!("“{name}” already is one of the contact's own details. Choose another attribute."))
}

async fn start_problem(chatbot: &Chatbot, id: Option<i64>) -> laravel::Result<Option<String>> {
    let Some(id) = id else {
        return Ok(Some("Choose the bot to start.".to_owned()));
    };
    if id == chatbot.id {
        return Ok(Some(
            "A bot can't start itself. Connect to its first step instead.".to_owned(),
        ));
    }

    Ok(match sibling(chatbot.company_id, id).await? {
        None => Some("The bot to start was deleted.".to_owned()),
        Some(other) if other.live_trigger.is_none() => Some(format!("Publish “{}” first.", other.name)),
        Some(other) if !other.active => Some(format!("Switch “{}” on first.", other.name)),
        Some(_) => None,
    })
}

async fn sibling(company_id: i64, id: i64) -> laravel::Result<Option<Chatbot>> {
    Chatbot::first_where(Chatbot::company_id.eq(company_id) & Chatbot::id.eq(id)).await
}

/// The name of a bot that leads back to this one without waiting for an answer.
async fn circle_of_bots(chatbot: &Chatbot, flow: &Flow) -> laravel::Result<Option<String>> {
    let mut seen = HashSet::new();
    let mut open = flow.starts_unanswered();

    while let Some(id) = open.pop() {
        if id == chatbot.id || !seen.insert(id) {
            continue;
        }
        let Some(other) = sibling(chatbot.company_id, id).await? else {
            continue;
        };
        let Some(version) = super::live_version(other.id).await? else {
            continue;
        };

        let next = version.flow.starts_unanswered();
        if next.contains(&chatbot.id) {
            return Ok(Some(other.name));
        }
        open.extend(next);
    }

    Ok(None)
}

async fn rule_problem(company_id: i64, rule: &Rule) -> laravel::Result<Option<String>> {
    let comparison = match rule {
        Rule::Contact { detail, is, value } => {
            if !["name", "first_name", "last_name", "phone", "email"].contains(&detail.as_str()) {
                return Ok(Some("Choose which contact detail to compare.".to_owned()));
            }
            Some((is, value))
        }
        Rule::Attribute { name, is, value } => {
            if !ContactAttribute::is_valid_name(name) {
                return Ok(Some("Choose which attribute to compare.".to_owned()));
            }
            Some((is, value))
        }
        Rule::LastAnswer { is, value } => Some((is, value)),
        Rule::Tag { tag_id, .. } => {
            let ids: Vec<i64> = tag_id.iter().copied().collect();
            let exists = !Tag::ids_in(company_id, &ids).await?.is_empty();

            return Ok((!exists).then(|| "Choose a tag to look for.".to_owned()));
        }
        Rule::List { contact_list_id, .. } => {
            let ids: Vec<i64> = contact_list_id.iter().copied().collect();
            let exists = !ContactList::ids_in(company_id, &ids).await?.is_empty();

            return Ok((!exists).then(|| "Choose a list to look for.".to_owned()));
        }
        Rule::Time { days, from, to } => {
            if days.is_empty() || days.iter().any(|day| !(1..=7).contains(day)) {
                return Ok(Some("Choose at least one day.".to_owned()));
            }
            let is_complete = time_of_day(from).is_some() && time_of_day(to).is_some();

            return Ok((!is_complete).then(|| "Choose the times it starts and ends.".to_owned()));
        }
        Rule::Subscribed { .. } => None,
    };

    let Some((is, value)) = comparison else {
        return Ok(None);
    };
    if is.needs_value() && value.trim().is_empty() {
        return Ok(Some("Fill in what to compare with.".to_owned()));
    }

    Ok((is.needs_number() && number(value).is_none()).then(|| "Fill in a number to compare with.".to_owned()))
}

fn distinct<'a>(ids: impl Iterator<Item = &'a i64>) -> Vec<i64> {
    let mut ids: Vec<i64> = ids.copied().collect();
    ids.sort_unstable();
    ids.dedup();

    ids
}

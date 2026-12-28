use std::collections::{BTreeMap, HashMap};

use laravel::model::create;
use serde::{Deserialize, Serialize};

use crate::models::chatbot_flow::Reference;
use crate::models::{Chatbot, Company, ContactList, Flow, MediaFile, MessageTemplate, StepAction, Tag, User};

const KIND: &str = "whatsapp-chatbot";
const FORMAT: u32 = 1;
pub const MAX_BYTES: usize = 512 * 1024;

/// A chatbot as a file. IDs mean nothing elsewhere, so the names of what the flow points to go with it.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChatbotFile {
    kind: String,
    format: u32,
    name: String,
    flow: serde_json::Value,
    #[serde(default)]
    names: Names,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Names {
    tags: BTreeMap<i64, String>,
    lists: BTreeMap<i64, String>,
    templates: BTreeMap<i64, String>,
    chatbots: BTreeMap<i64, String>,
    files: BTreeMap<i64, String>,
    people: BTreeMap<i64, String>,
}

impl Names {
    fn of(&self, reference: Reference) -> Option<&str> {
        let (names, id) = match reference {
            Reference::Tag(id) => (&self.tags, id),
            Reference::List(id) => (&self.lists, id),
            Reference::Template(id) => (&self.templates, id),
            Reference::Chatbot(id) => (&self.chatbots, id),
            Reference::File(id) => (&self.files, id),
            Reference::User(id) => (&self.people, id),
        };

        names.get(&id).map(String::as_str)
    }
}

/// The draft as JSON, without the values of headers, which usually are passwords.
pub async fn export(chatbot: &Chatbot) -> laravel::Result<Vec<u8>> {
    let mut flow: Flow = (*chatbot.draft).clone();
    for step in &mut flow.steps {
        if let StepAction::Call { headers, .. } = &mut step.action {
            for header in headers {
                header.value.clear();
            }
        }
    }

    let company_id = chatbot.company_id;
    let mut names = Names::default();
    for reference in flow.references() {
        match reference {
            Reference::Tag(id) => {
                if let Some(tag) = Tag::first_where(Tag::company_id.eq(company_id) & Tag::id.eq(id)).await? {
                    names.tags.insert(id, tag.name);
                }
            }
            Reference::List(id) => {
                let list =
                    ContactList::first_where(ContactList::company_id.eq(company_id) & ContactList::id.eq(id)).await?;
                if let Some(list) = list {
                    names.lists.insert(id, list.name);
                }
            }
            Reference::Template(id) => {
                if let Some(template) = super::checks::template(company_id, Some(id)).await? {
                    names.templates.insert(id, template.name);
                }
            }
            Reference::Chatbot(id) => {
                let other = Chatbot::first_where(Chatbot::company_id.eq(company_id) & Chatbot::id.eq(id)).await?;
                if let Some(other) = other {
                    names.chatbots.insert(id, other.name);
                }
            }
            Reference::File(id) => {
                let file = MediaFile::first_where(MediaFile::company_id.eq(company_id) & MediaFile::id.eq(id)).await?;
                if let Some(file) = file {
                    names.files.insert(id, file.name);
                }
            }
            Reference::User(id) => {
                if let Some(user) = member(company_id, id).await? {
                    names.people.insert(id, user.name);
                }
            }
        }
    }

    Ok(serde_json::to_vec_pretty(&ChatbotFile {
        kind: KIND.to_owned(),
        format: FORMAT,
        name: chatbot.name.clone(),
        flow: serde_json::to_value(&flow)?,
        names,
    })?)
}

pub struct Imported {
    pub chatbot: Chatbot,
    /// What the file mentions and this company doesn't have, which was left out.
    pub missing: Vec<String>,
}

/// Makes a new chatbot, switched off and unpublished, from an exported file. Everything it points to is looked up by
/// name in this company, so a file can't reach anything of another one. `Err` explains what's wrong with the file.
pub async fn import(company: &Company, bytes: &[u8]) -> laravel::Result<Result<Imported, String>> {
    let file: ChatbotFile = match serde_json::from_slice(bytes) {
        Ok(file) => file,
        Err(_) => return Ok(Err("This isn't a file that was exported from a chatbot.".to_owned())),
    };
    if file.kind != KIND || file.format != FORMAT {
        return Ok(Err("This file comes from another app or a newer version.".to_owned()));
    }
    let name = file.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Ok(Err("The chatbot in this file has no usable name.".to_owned()));
    }
    let mut flow = match Flow::read(file.flow) {
        Ok(flow) => flow,
        Err(problem) => return Ok(Err(format!("The chatbot in this file isn't valid: {problem}"))),
    };

    let mut found = HashMap::new();
    let mut missing = Vec::new();
    for reference in flow.references() {
        let name = file.names.of(reference);
        match find(company.id, reference, name).await? {
            Some(id) => {
                found.insert(reference, id);
            }
            None => missing.push(described(reference, name)),
        }
    }
    missing.sort();
    missing.dedup();
    flow.map_references(|reference| found.get(&reference).copied());

    let chatbot = create!(Chatbot {
        company: company,
        name: name,
        draft: flow,
    })
    .await?;

    Ok(Ok(Imported { chatbot, missing }))
}

async fn find(company_id: i64, reference: Reference, name: Option<&str>) -> laravel::Result<Option<i64>> {
    let Some(name) = name else {
        return Ok(None);
    };

    Ok(match reference {
        Reference::Tag(_) => Tag::first_where(Tag::company_id.eq(company_id) & Tag::name.eq(name))
            .await?
            .map(|tag| tag.id),
        Reference::List(_) => {
            ContactList::first_where(ContactList::company_id.eq(company_id) & ContactList::name.eq(name))
                .await?
                .map(|list| list.id)
        }
        Reference::Template(_) => {
            MessageTemplate::first_where(MessageTemplate::company_id.eq(company_id) & MessageTemplate::name.eq(name))
                .await?
                .map(|template| template.id)
        }
        Reference::Chatbot(_) => Chatbot::first_where(Chatbot::company_id.eq(company_id) & Chatbot::name.eq(name))
            .await?
            .map(|chatbot| chatbot.id),
        // Many files share a name such as `image.jpg`, and people can too, so these need the same ID as well...
        Reference::File(id) => MediaFile::first_where(
            MediaFile::company_id.eq(company_id) & MediaFile::id.eq(id) & MediaFile::name.eq(name),
        )
        .await?
        .map(|file| file.id),
        Reference::User(id) => member(company_id, id)
            .await?
            .filter(|user| user.name == name)
            .map(|_| id),
    })
}

async fn member(company_id: i64, id: i64) -> laravel::Result<Option<User>> {
    let Ok(id) = u64::try_from(id) else {
        return Ok(None);
    };

    Company::find_or_fail(company_id)
        .await?
        .users()
        .query()
        .filter(User::id.eq(id))
        .first()
        .await
}

fn described(reference: Reference, name: Option<&str>) -> String {
    let kind = match reference {
        Reference::Tag(_) => "tag",
        Reference::List(_) => "list",
        Reference::Template(_) => "template",
        Reference::Chatbot(_) => "chatbot",
        Reference::File(_) => "file",
        Reference::User(_) => "team member",
    };

    match name {
        Some(name) => format!("{kind} “{}”", name.chars().take(60).collect::<String>()),
        None => format!("a {kind}"),
    }
}

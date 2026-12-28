use std::collections::HashSet;

use laravel::db;
use laravel::validation::InvalidInput;
use serde::{Deserialize, Deserializer, Serialize};

use crate::models::{MediaFile, MediaKind};

/// Everything the app can send inside WhatsApp's 24-hour window, whoever sends it: a member in the inbox, a quick reply
/// or an automation. `services::whatsapp` turns it into Meta's format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, db::Json)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessageContent {
    Text {
        #[serde(default, deserialize_with = "blank_when_missing")]
        body: String,
    },
    Image {
        #[serde(default, deserialize_with = "blank_when_missing")]
        media_id: i64,
        #[serde(default)]
        caption: Option<String>,
    },
    Video {
        #[serde(default, deserialize_with = "blank_when_missing")]
        media_id: i64,
        #[serde(default)]
        caption: Option<String>,
    },
    Audio {
        #[serde(default, deserialize_with = "blank_when_missing")]
        media_id: i64,
    },
    Document {
        #[serde(default, deserialize_with = "blank_when_missing")]
        media_id: i64,
        #[serde(default)]
        caption: Option<String>,
    },
    Buttons {
        #[serde(default)]
        header: Option<String>,
        #[serde(default, deserialize_with = "blank_when_missing")]
        body: String,
        #[serde(default)]
        footer: Option<String>,
        buttons: Vec<ReplyButton>,
    },
    List {
        #[serde(default)]
        header: Option<String>,
        #[serde(default, deserialize_with = "blank_when_missing")]
        body: String,
        #[serde(default)]
        footer: Option<String>,
        /// The text on the button that opens the list.
        #[serde(default, deserialize_with = "blank_when_missing")]
        button: String,
        sections: Vec<ListSection>,
    },
    UrlButton {
        #[serde(default)]
        header: Option<String>,
        #[serde(default, deserialize_with = "blank_when_missing")]
        body: String,
        #[serde(default)]
        footer: Option<String>,
        #[serde(default, deserialize_with = "blank_when_missing")]
        button: String,
        #[serde(default, deserialize_with = "blank_when_missing")]
        url: String,
    },
    LocationRequest {
        #[serde(default, deserialize_with = "blank_when_missing")]
        body: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplyButton {
    /// Comes back when the contact taps the button. Left blank, the app fills it in.
    #[serde(default, deserialize_with = "blank_when_missing")]
    pub id: String,
    #[serde(default, deserialize_with = "blank_when_missing")]
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListSection {
    #[serde(default, deserialize_with = "blank_when_missing")]
    pub title: String,
    pub rows: Vec<ListRow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListRow {
    #[serde(default, deserialize_with = "blank_when_missing")]
    pub id: String,
    #[serde(default, deserialize_with = "blank_when_missing")]
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
}

impl MessageContent {
    pub fn text(body: impl Into<String>) -> Self {
        MessageContent::Text { body: body.into() }
    }

    /// The uploaded file it sends, and the kind that file has to be.
    pub fn media(&self) -> Option<(i64, MediaKind)> {
        match self {
            MessageContent::Image { media_id, .. } => Some((*media_id, MediaKind::Image)),
            MessageContent::Video { media_id, .. } => Some((*media_id, MediaKind::Video)),
            MessageContent::Audio { media_id } => Some((*media_id, MediaKind::Audio)),
            MessageContent::Document { media_id, .. } => Some((*media_id, MediaKind::Document)),
            _ => None,
        }
    }

    /// One readable line or paragraph, for lists, previews and notifications.
    pub fn summary(&self) -> String {
        match self {
            MessageContent::Text { body }
            | MessageContent::Buttons { body, .. }
            | MessageContent::List { body, .. }
            | MessageContent::UrlButton { body, .. }
            | MessageContent::LocationRequest { body } => body.clone(),
            MessageContent::Image { caption, .. } => labelled(MediaKind::Image, caption.as_deref()),
            MessageContent::Video { caption, .. } => labelled(MediaKind::Video, caption.as_deref()),
            MessageContent::Document { caption, .. } => labelled(MediaKind::Document, caption.as_deref()),
            MessageContent::Audio { .. } => labelled(MediaKind::Audio, None),
        }
    }

    /// Trims every text, drops blank optional ones, and gives buttons and rows without an ID one of their own.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        match &mut self {
            MessageContent::Text { body } | MessageContent::LocationRequest { body } => trim(body),
            MessageContent::Image { caption, .. }
            | MessageContent::Video { caption, .. }
            | MessageContent::Document { caption, .. } => trim_optional(caption),
            MessageContent::Audio { .. } => {}
            MessageContent::Buttons {
                header,
                body,
                footer,
                buttons,
            } => {
                trim_optional(header);
                trim(body);
                trim_optional(footer);
                for button in buttons.iter_mut() {
                    trim(&mut button.title);
                }
                fill_ids(buttons.iter_mut().map(|button| &mut button.id).collect(), "button");
            }
            MessageContent::List {
                header,
                body,
                footer,
                button,
                sections,
            } => {
                trim_optional(header);
                trim(body);
                trim_optional(footer);
                trim(button);
                let mut ids = Vec::new();
                for section in sections {
                    trim(&mut section.title);
                    for row in &mut section.rows {
                        trim(&mut row.title);
                        trim_optional(&mut row.description);
                        ids.push(&mut row.id);
                    }
                }
                fill_ids(ids, "row");
            }
            MessageContent::UrlButton {
                header,
                body,
                footer,
                button,
                url,
            } => {
                trim_optional(header);
                trim(body);
                trim_optional(footer);
                trim(button);
                trim(url);
            }
        }

        self
    }

    /// Checks Meta's limits, and that the file belongs to the company. Errors are named after `field`, such as
    /// `content.buttons.0.title`.
    pub async fn validate(&self, company_id: i64, field: &str) -> laravel::Result<()> {
        let mut errors = self.limit_errors(field);

        if let Some((media_id, kind)) = self.media() {
            let file =
                MediaFile::first_where(MediaFile::company_id.eq(company_id) & MediaFile::id.eq(media_id)).await?;
            if file.is_none_or(|file| file.kind != kind) {
                errors.add(
                    format!("{field}.media_id"),
                    format!("Choose {} to send.", article(kind)),
                );
            }
        }

        if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
    }

    fn limit_errors(&self, field: &str) -> InvalidInput {
        let mut check = Limits {
            field,
            errors: InvalidInput::new(),
        };

        match self {
            MessageContent::Text { body } => check.required("body", body, 4096),
            MessageContent::LocationRequest { body } => check.required("body", body, 1024),
            MessageContent::Image { caption, .. }
            | MessageContent::Video { caption, .. }
            | MessageContent::Document { caption, .. } => check.optional("caption", caption.as_deref(), 1024),
            MessageContent::Audio { .. } => {}
            MessageContent::Buttons {
                header,
                body,
                footer,
                buttons,
            } => {
                check.frame(header.as_deref(), body, 1024, footer.as_deref());
                if !(1..=3).contains(&buttons.len()) {
                    check.add("buttons", "Add between 1 and 3 buttons.");
                }
                for (index, button) in buttons.iter().enumerate() {
                    check.required(&format!("buttons.{index}.title"), &button.title, 20);
                    check.optional(&format!("buttons.{index}.id"), Some(&button.id), 256);
                }
                if has_duplicates(buttons.iter().map(|button| button.title.to_lowercase()))
                    || has_duplicates(buttons.iter().map(|button| button.id.clone()))
                {
                    check.add("buttons", "Give every button a different text.");
                }
            }
            MessageContent::List {
                header,
                body,
                footer,
                button,
                sections,
            } => {
                check.frame(header.as_deref(), body, 4096, footer.as_deref());
                check.required("button", button, 20);
                check.sections(sections);
            }
            MessageContent::UrlButton {
                header,
                body,
                footer,
                button,
                url,
            } => {
                check.frame(header.as_deref(), body, 1024, footer.as_deref());
                check.required("button", button, 20);
                if !is_web_address(url) {
                    check.add("url", "Enter a web address that starts with https:// or http://.");
                }
            }
        }

        check.errors
    }
}

/// Whether it is a complete `http` or `https` address, no longer than Meta takes.
pub fn is_web_address(url: &str) -> bool {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));

    rest.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        && url.chars().count() <= 2000
        && !url.contains(char::is_whitespace)
}

struct Limits<'a> {
    field: &'a str,
    errors: InvalidInput,
}

impl Limits<'_> {
    fn add(&mut self, name: &str, message: impl Into<String>) {
        self.errors.add(format!("{}.{name}", self.field), message);
    }

    fn required(&mut self, name: &str, value: &str, max: usize) {
        if value.trim().is_empty() {
            self.add(name, "This can't be empty.");
        }
        self.optional(name, Some(value), max);
    }

    fn optional(&mut self, name: &str, value: Option<&str>, max: usize) {
        if value.is_some_and(|value| value.chars().count() > max) {
            self.add(name, format!("Use at most {max} characters."));
        }
    }

    fn frame(&mut self, header: Option<&str>, body: &str, max_body: usize, footer: Option<&str>) {
        self.optional("header", header, 60);
        self.required("body", body, max_body);
        self.optional("footer", footer, 60);
    }

    fn sections(&mut self, sections: &[ListSection]) {
        let rows: Vec<&ListRow> = sections.iter().flat_map(|section| &section.rows).collect();
        if !(1..=10).contains(&rows.len()) {
            self.add("sections", "Add between 1 and 10 options.");
        }
        if has_duplicates(rows.iter().map(|row| row.id.clone())) {
            self.add("sections", "Give every option a different ID.");
        }

        for (index, section) in sections.iter().enumerate() {
            let name = format!("sections.{index}");
            if sections.len() > 1 {
                self.required(&format!("{name}.title"), &section.title, 24);
            } else {
                self.optional(&format!("{name}.title"), Some(&section.title), 24);
            }
            if section.rows.is_empty() {
                self.add(&format!("{name}.rows"), "Add at least one option.");
            }
            for (index, row) in section.rows.iter().enumerate() {
                self.required(&format!("{name}.rows.{index}.title"), &row.title, 24);
                self.optional(
                    &format!("{name}.rows.{index}.description"),
                    row.description.as_deref(),
                    72,
                );
                self.optional(&format!("{name}.rows.{index}.id"), Some(&row.id), 200);
            }
        }
    }
}

/// What a contact sent, when it's more than text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, db::Json)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ReceivedContent {
    Media {
        kind: MediaKind,
        wa_media_id: String,
        mime_type: String,
        name: Option<String>,
        caption: Option<String>,
        /// The downloaded file, or `None` while it's still on its way...
        media_id: Option<i64>,
        #[serde(default)]
        failed: bool,
    },
    Location {
        latitude: f64,
        longitude: f64,
        name: Option<String>,
        address: Option<String>,
    },
    Contacts {
        contacts: Vec<ContactCard>,
    },
    /// The button or list option they chose, with the ID it was sent with.
    Choice {
        id: String,
        title: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContactCard {
    pub name: String,
    pub organization: Option<String>,
    pub phones: Vec<String>,
    pub emails: Vec<String>,
}

impl ReceivedContent {
    pub fn summary(&self) -> String {
        match self {
            ReceivedContent::Media {
                kind, caption, name, ..
            } => labelled(*kind, caption.as_deref().or(name.as_deref())),
            ReceivedContent::Location { name, address, .. } => match name.as_ref().or(address.as_ref()) {
                Some(place) => format!("Location: {place}"),
                None => "Location".to_owned(),
            },
            ReceivedContent::Contacts { contacts } => {
                let names: Vec<&str> = contacts.iter().map(|contact| contact.name.as_str()).collect();
                format!("Contact: {}", names.join(", "))
            }
            ReceivedContent::Choice { title, .. } => title.clone(),
        }
    }

    /// The words the contact wrote or chose, which keywords are compared with.
    pub fn words(&self) -> Option<&str> {
        match self {
            ReceivedContent::Media { caption, .. } => caption.as_deref(),
            ReceivedContent::Choice { title, .. } => Some(title),
            ReceivedContent::Location { .. } | ReceivedContent::Contacts { .. } => None,
        }
    }
}

fn labelled(kind: MediaKind, detail: Option<&str>) -> String {
    match detail {
        Some(detail) => format!("{}: {detail}", kind.label()),
        None => kind.label().to_owned(),
    }
}

fn article(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => "an image",
        MediaKind::Video => "a video",
        MediaKind::Audio => "an audio file",
        MediaKind::Document => "a document",
        MediaKind::Sticker => "a sticker",
    }
}

fn trim(text: &mut String) {
    *text = text.trim().to_owned();
}

fn trim_optional(text: &mut Option<String>) {
    *text = text
        .take()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
}

fn fill_ids(ids: Vec<&mut String>, prefix: &str) {
    let taken: HashSet<String> = ids.iter().map(|id| id.trim().to_owned()).collect();
    let mut free = (1..)
        .map(|number| format!("{prefix}-{number}"))
        .filter(|id| !taken.contains(id));

    for id in ids {
        trim(id);
        if id.is_empty() {
            *id = free.next().unwrap_or_default();
        }
    }
}

fn has_duplicates(values: impl Iterator<Item = String>) -> bool {
    let mut seen = HashSet::new();

    !values.into_iter().all(|value| seen.insert(value))
}

/// Forms send blank fields as `null`. Those become blank here, so that `validate` can name the field that needs
/// filling in instead of the whole content being refused.
fn blank_when_missing<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

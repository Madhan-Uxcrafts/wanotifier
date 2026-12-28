use laravel::db::{self, Json};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::InvalidInput;
use serde::{Deserialize, Serialize};

use crate::models::message_content::is_web_address;
use crate::models::{Company, MediaKind};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TemplateCategory {
    Marketing,
    Utility,
    Authentication,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TemplateStatus {
    Draft,
    Pending,
    Approved,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ButtonKind {
    QuickReply,
    Url,
    PhoneNumber,
    /// Copies `TemplateButton::value`, or another code given when sending.
    CopyCode,
}

#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TemplateButton {
    pub kind: ButtonKind,
    #[validate(required, max_length(40))]
    pub text: String,
    #[validate(max_length(2000))]
    pub value: Option<String>,
    /// What a website address's `{{1}}` might be, which Meta asks for when reviewing the template.
    #[serde(default)]
    #[validate(max_length(2000))]
    pub example: Option<String>,
}

impl TemplateButton {
    /// Whether every message has to say what goes in this button.
    pub fn needs_value(&self) -> bool {
        match self.kind {
            ButtonKind::Url => self.value.as_deref().is_some_and(|url| url.contains("{{1}}")),
            ButtonKind::CopyCode => true,
            ButtonKind::QuickReply | ButtonKind::PhoneNumber => false,
        }
    }

    fn error(&self) -> Option<&'static str> {
        let value = self.value.as_deref().unwrap_or_default();

        match self.kind {
            ButtonKind::QuickReply => None,
            ButtonKind::Url => {
                let address = value.strip_suffix("{{1}}").unwrap_or(value);
                if !is_web_address(address) {
                    Some("Enter a web address that starts with https:// or http://.")
                } else if address.contains("{{") || address.contains("}}") {
                    Some("A web address can only have one variable, {{1}}, at its end.")
                } else if self.needs_value() && self.example.as_deref().unwrap_or_default().trim().is_empty() {
                    Some("Give an example of what replaces {{1}}.")
                } else {
                    None
                }
            }
            ButtonKind::PhoneNumber => {
                let digits = value.chars().filter(char::is_ascii_digit).count();
                let valid = value
                    .chars()
                    .all(|character| character.is_ascii_digit() || "+ -()".contains(character));

                (!valid || !(7..=20).contains(&digits)).then_some("Enter the number with its country code.")
            }
            ButtonKind::CopyCode => (!(1..=MAX_CODE).contains(&value.trim().chars().count()))
                .then_some("Enter an example code of at most 20 characters."),
        }
    }
}

/// The longest code that a copy-code button takes.
const MAX_CODE: usize = 20;

/// What one message fills into a template: the header's file, the body's variables, and one value for each button that
/// needs one, in order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, db::Json)]
#[serde(default)]
pub struct TemplateValues {
    pub header_media_id: Option<i64>,
    pub body_params: Vec<String>,
    pub button_params: Vec<String>,
}

impl From<Vec<String>> for TemplateValues {
    fn from(body_params: Vec<String>) -> Self {
        TemplateValues {
            body_params,
            ..TemplateValues::default()
        }
    }
}

#[model]
pub struct MessageTemplate {
    pub id: i64,
    pub company_id: i64,
    pub name: String,
    pub category: TemplateCategory,
    pub language: String,
    pub header_text: Option<String>,
    /// Set when the header is a file instead of text.
    pub header_media_kind: Option<MediaKind>,
    /// The sample that Meta reviews, which is also sent when a message doesn't choose a file.
    pub header_media_id: Option<i64>,
    pub body: String,
    pub footer: Option<String>,
    #[default]
    pub buttons: Json<Vec<TemplateButton>>,
    #[default]
    pub status: TemplateStatus,
    pub meta_template_id: Option<String>,
    pub rejection_reason: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
}

impl MessageTemplate {
    pub fn is_approved() -> db::Condition {
        MessageTemplate::status.eq(TemplateStatus::Approved)
    }

    /// How many `{{n}}` placeholders the body uses, which Meta requires to be numbered from 1 without gaps...
    pub fn variable_count(&self) -> usize {
        (1..)
            .take_while(|index| self.body.contains(&format!("{{{{{index}}}}}")))
            .count()
    }

    /// How many buttons need a value in every message.
    pub fn button_value_count(&self) -> usize {
        self.buttons.iter().filter(|button| button.needs_value()).count()
    }

    /// Checks Meta's rules for a template's buttons together.
    pub fn button_errors(category: TemplateCategory, buttons: &[TemplateButton]) -> InvalidInput {
        let mut errors = InvalidInput::new();

        for (index, button) in buttons.iter().enumerate() {
            if let Some(error) = button.error() {
                errors.add(format!("buttons.{index}.value"), error);
            }
        }

        let count = |kind| buttons.iter().filter(|button| button.kind == kind).count();
        if buttons.len() > 10 {
            errors.add("buttons", "A template can have at most 10 buttons.");
        }
        if count(ButtonKind::Url) > 2 {
            errors.add("buttons", "A template can have at most 2 website buttons.");
        }
        if count(ButtonKind::PhoneNumber) > 1 {
            errors.add("buttons", "A template can have at most 1 phone button.");
        }
        if count(ButtonKind::CopyCode) > 1 {
            errors.add("buttons", "A template can have at most 1 copy-code button.");
        }
        if count(ButtonKind::CopyCode) > 0 && category == TemplateCategory::Authentication {
            errors.add("buttons", "Copy-code buttons are for marketing and utility templates.");
        }

        let switches = buttons
            .windows(2)
            .filter(|pair| (pair[0].kind == ButtonKind::QuickReply) != (pair[1].kind == ButtonKind::QuickReply))
            .count();
        if switches > 1 {
            errors.add(
                "buttons",
                "Keep the quick replies together, before or after the other buttons.",
            );
        }

        errors
    }

    /// Checks the variables of one message. `actions::templates::check_values` also checks the header's file.
    pub fn value_errors(&self, values: &TemplateValues) -> InvalidInput {
        let mut errors = InvalidInput::new();
        let is_blank = |value: &String| value.trim().is_empty();

        if values.body_params.len() != self.variable_count() || values.body_params.iter().any(is_blank) {
            errors.add("body_params", "Fill in every variable in the template.");
        }
        if values.button_params.len() != self.button_value_count() || values.button_params.iter().any(is_blank) {
            errors.add("button_params", "Fill in the value of every button.");
        }

        let buttons = self.buttons.iter().filter(|button| button.needs_value());
        for (index, (button, value)) in buttons.zip(&values.button_params).enumerate() {
            let max = if button.kind == ButtonKind::CopyCode {
                MAX_CODE
            } else {
                2000
            };
            if value.trim().chars().count() > max {
                errors.add(
                    format!("button_params.{index}"),
                    format!("Use at most {max} characters."),
                );
            }
        }

        errors
    }

    pub fn render(&self, params: &[String]) -> String {
        params
            .iter()
            .enumerate()
            .fold(self.body.clone(), |body, (index, value)| {
                body.replace(&format!("{{{{{}}}}}", index + 1), value)
            })
    }
}

#[factory(MessageTemplate)]
pub struct MessageTemplateFactory;

impl MessageTemplateFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<MessageTemplate> {
        create!(MessageTemplate {
            company: Company::factory(),
            name: fake.unique().slug().replace('-', "_"),
            category: TemplateCategory::Marketing,
            language: "en_US",
            body: "Hello {{1}}, thanks for being with us!",
        })
    }

    pub fn approved(self) -> Self {
        self.state(|template, _| template.status(TemplateStatus::Approved))
    }
}

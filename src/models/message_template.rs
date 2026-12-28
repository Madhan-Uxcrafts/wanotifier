use laravel::db::{self, Json};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Company;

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
}

#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TemplateButton {
    pub kind: ButtonKind,
    #[validate(required, max_length(25))]
    pub text: String,
    #[validate(max_length(2000))]
    pub value: Option<String>,
}

#[model]
pub struct MessageTemplate {
    pub id: i64,
    pub company_id: i64,
    pub name: String,
    pub category: TemplateCategory,
    pub language: String,
    pub header_text: Option<String>,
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

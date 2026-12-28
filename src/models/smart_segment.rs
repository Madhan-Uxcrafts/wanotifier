use laravel::db::{self, Condition, Json};
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Company, Contact, ContactAttribute, ContactList, Tag};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SegmentField {
    List,
    Tag,
    Attribute,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SegmentOperator {
    Equals,
    NotEquals,
    Contains,
    StartsWith,
    EndsWith,
}

/// Compares a contact's lists, tags or one attribute. For lists and tags, `value` is the record's ID.
#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, db::Json)]
pub struct SegmentCondition {
    pub field: SegmentField,
    #[validate(required_if(field, "attribute"), max_length(50))]
    pub attribute: Option<String>,
    pub operator: SegmentOperator,
    #[validate(required, max_length(500))]
    pub value: String,
}

/// Conditions that a contact must all meet.
#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, db::Json)]
pub struct SegmentGroup {
    #[validate(required, max_items(10))]
    pub conditions: Vec<SegmentCondition>,
}

/// A saved filter whose contacts are looked up each time it's used. A contact belongs when it meets any one group.
#[model]
pub struct SmartSegment {
    pub id: i64,
    pub company_id: i64,
    pub name: String,
    pub filters: Json<Vec<SegmentGroup>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
}

impl SmartSegment {
    /// The first of the company's segments with a condition on this list or tag.
    pub async fn using(company_id: i64, field: SegmentField, id: i64) -> laravel::Result<Option<SmartSegment>> {
        let segments = SmartSegment::query()
            .filter(SmartSegment::company_id.eq(company_id))
            .order_by(SmartSegment::name)
            .get()
            .await?;

        Ok(segments.into_iter().find(|segment| {
            segment
                .filters
                .iter()
                .flat_map(|group| group.conditions.iter())
                .any(|condition| condition.field == field && condition.record_id() == id)
        }))
    }

    pub fn matches(filters: &[SegmentGroup]) -> Condition {
        db::any(
            filters
                .iter()
                .map(|group| db::all(group.conditions.iter().map(SegmentCondition::matches))),
        )
    }
}

impl SegmentCondition {
    fn matches(&self) -> Condition {
        let found = match self.field {
            SegmentField::List => Contact::contact_lists.exists_where(ContactList::id.eq(self.record_id())),
            SegmentField::Tag => Contact::tags.exists_where(Tag::id.eq(self.record_id())),
            SegmentField::Attribute => {
                let name = self.attribute.as_deref().unwrap_or_default();
                let value = match self.operator {
                    SegmentOperator::Equals | SegmentOperator::NotEquals => ContactAttribute::value.eq(&self.value),
                    SegmentOperator::Contains => ContactAttribute::value.contains(&self.value),
                    SegmentOperator::StartsWith => ContactAttribute::value.starts_with(&self.value),
                    SegmentOperator::EndsWith => ContactAttribute::value.ends_with(&self.value),
                };

                Contact::custom_attributes.exists_where(ContactAttribute::name.eq(name) & value)
            }
        };

        if self.operator != SegmentOperator::NotEquals {
            return found;
        }

        // Everyone is outside a list or tag that no longer exists, which must not make the segment match everyone...
        match self.field {
            SegmentField::List => {
                !found & db::exists(ContactList::query().filter(ContactList::id.eq(self.record_id())))
            }
            SegmentField::Tag => !found & db::exists(Tag::query().filter(Tag::id.eq(self.record_id()))),
            SegmentField::Attribute => !found,
        }
    }

    fn record_id(&self) -> i64 {
        self.value.parse().unwrap_or_default()
    }
}

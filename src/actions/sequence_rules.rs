use laravel::db::{self, Condition};
use laravel::model::Relation;

use crate::http::resources::ContactResource;
use crate::models::{
    Contact, ContactAttribute, RuleJoin, SegmentCondition, SegmentField, SegmentGroup, SegmentOperator, SequenceRules,
    SmartSegment,
};

impl SequenceRules {
    /// Whether a change made the rules come true. At least one of them must have become true by it, so a change to
    /// something else never counts. `before` is `None` for a new contact.
    pub fn triggered(&self, before: Option<&ContactResource>, after: &ContactResource) -> bool {
        let was_true = |condition: &SegmentCondition| match before {
            Some(before) => is_true(condition, before),
            // Someone new hasn't lost anything...
            None => SequenceRules::is_loss(condition),
        };
        let became_true = self
            .conditions
            .iter()
            .any(|condition| !was_true(condition) && is_true(condition, after));

        became_true
            && match self.joined_by {
                RuleJoin::Any => true,
                RuleJoin::All => self.conditions.iter().all(|condition| is_true(condition, after)),
            }
    }

    /// Whether the rules are true for the contact as they are, without knowing what changed. Not being in a list says
    /// nothing about having left it, so rules about losing something only count next to others.
    pub fn already_true(&self, contact: &ContactResource) -> bool {
        let mut telling = self
            .conditions
            .iter()
            .filter(|condition| !SequenceRules::is_loss(condition));

        match self.joined_by {
            RuleJoin::Any => telling.any(|condition| is_true(condition, contact)),
            RuleJoin::All => {
                telling.next().is_some() && self.conditions.iter().all(|condition| is_true(condition, contact))
            }
        }
    }

    /// The same as `already_true`, for a query of contacts.
    pub fn is_already_true(&self) -> Condition {
        let telling: Vec<Condition> = self
            .conditions
            .iter()
            .filter(|condition| !SequenceRules::is_loss(condition))
            .map(matches)
            .collect();

        match self.joined_by {
            RuleJoin::All if !telling.is_empty() => db::all(self.conditions.iter().map(matches)),
            _ => db::any(telling),
        }
    }

    /// Whether contacts who were there before the rules can meet them, and so could be added by hand.
    pub fn can_be_already_true(&self) -> bool {
        self.conditions
            .iter()
            .any(|condition| !SequenceRules::is_loss(condition))
    }
}

fn is_true(condition: &SegmentCondition, contact: &ContactResource) -> bool {
    let wanted = &condition.value;
    let has = match condition.field {
        SegmentField::List => contact.lists.iter().any(|list| list.id.to_string() == *wanted),
        SegmentField::Tag => contact.tags.iter().any(|tag| tag.id.to_string() == *wanted),
        SegmentField::Attribute => {
            let name = condition.attribute.as_deref().unwrap_or_default();

            return contact
                .attributes
                .get(name)
                .is_some_and(|value| compare(condition.operator, value, wanted));
        }
    };

    has == (condition.operator != SegmentOperator::NotEquals)
}

/// Compares in the same way as the database does for smart segments, which only ignores case for parts of a value.
fn compare(operator: SegmentOperator, value: &str, wanted: &str) -> bool {
    let (lower_value, lower_wanted) = (value.to_lowercase(), wanted.to_lowercase());

    match operator {
        SegmentOperator::Equals => value == wanted,
        SegmentOperator::NotEquals => value != wanted,
        SegmentOperator::Contains => lower_value.contains(&lower_wanted),
        SegmentOperator::StartsWith => lower_value.starts_with(&lower_wanted),
        SegmentOperator::EndsWith => lower_value.ends_with(&lower_wanted),
    }
}

fn matches(condition: &SegmentCondition) -> Condition {
    let matches = SmartSegment::matches(&[SegmentGroup {
        conditions: vec![condition.clone()],
    }]);
    if condition.field != SegmentField::Attribute || condition.operator != SegmentOperator::NotEquals {
        return matches;
    }

    // A segment's “not equal” includes contacts without the attribute, but nothing about them changed...
    let name = condition.attribute.as_deref().unwrap_or_default();

    matches & Contact::custom_attributes.exists_where(ContactAttribute::name.eq(name))
}

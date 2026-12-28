use laravel::db::{Condition, Json};
use laravel::model::{BelongsTo, BelongsToMany, Faker, HasMany, IntoCreate, Relation, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Company, Contact, ContactList, Message, MessageStatus, MessageTemplate, SmartSegment, Tag, User};

#[model]
pub struct Campaign {
    pub id: i64,
    pub company_id: i64,
    /// Whoever sent or scheduled it, who also gets the summary.
    pub user_id: Option<u64>,
    pub title: String,
    pub message_template_id: i64,
    #[default]
    pub body_params: Json<Vec<String>>,
    pub header_media_id: Option<i64>,
    #[default]
    pub button_params: Json<Vec<String>>,
    pub scheduled_at: Option<Timestamp>,
    pub launched_at: Option<Timestamp>,
    /// Why it couldn't start when it was due.
    pub launch_error: Option<String>,
    /// Set while saved messages may not be on the queue yet, so that they are queued even if a process stops in between.
    pub unqueued_since: Option<Timestamp>,
    /// How many hours to wait before each retry of a failed message.
    #[default]
    pub retry_waits: Json<Vec<i32>>,
    pub sent_tag_id: Option<i64>,
    pub delivered_tag_id: Option<i64>,
    pub read_tag_id: Option<i64>,
    pub failed_tag_id: Option<i64>,
    #[default]
    pub unsubscribe_unreachable: bool,
    pub summary_after_hours: Option<i32>,
    pub finished_at: Option<Timestamp>,
    pub summary_sent_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
    #[belongs_to]
    pub message_template: BelongsTo<MessageTemplate>,
    #[belongs_to_many]
    pub contact_lists: BelongsToMany<ContactList>,
    #[belongs_to_many]
    pub smart_segments: BelongsToMany<SmartSegment>,
    /// When there are any, only contacts with at least one of these get the broadcast.
    #[belongs_to_many(table = "campaign_included_tag")]
    pub included_tags: BelongsToMany<Tag>,
    #[belongs_to_many(table = "campaign_excluded_tag")]
    pub excluded_tags: BelongsToMany<Tag>,
    #[has_many]
    pub messages: HasMany<Message>,
}

impl Campaign {
    pub fn is_launched(&self) -> bool {
        self.launched_at.is_some()
    }

    pub fn due() -> Condition {
        Campaign::launched_at.is_null()
            & Campaign::launch_error.is_null()
            & Campaign::scheduled_at.le(laravel::now().timestamp())
    }

    pub fn is_due(&self) -> bool {
        !self.is_launched()
            && self.launch_error.is_none()
            && self.scheduled_at.is_some_and(|at| at <= laravel::now().timestamp())
    }

    /// Fills the template's `{{n}}` values for one contact, whose `custom_attributes` must be loaded.
    pub fn params_for(&self, contact: &Contact) -> Vec<String> {
        contact.personalize_all(&self.body_params)
    }

    /// Fills the values of the template's buttons in the same way.
    pub fn button_params_for(&self, contact: &Contact) -> Vec<String> {
        contact.personalize_all(&self.button_params)
    }

    /// How many hours to wait after this many attempts failed, or `None` when there are no retries left.
    pub fn retry_wait(&self, attempts: i32) -> Option<i32> {
        let index = usize::try_from(attempts - 1).ok()?;

        self.retry_waits.get(index).copied()
    }

    /// The tags for contacts whose message got this far. Meta can skip steps, so each one includes those before it.
    pub fn tags_for(&self, status: MessageStatus) -> Vec<i64> {
        let tags = match status {
            MessageStatus::Sent => vec![self.sent_tag_id],
            MessageStatus::Delivered => vec![self.sent_tag_id, self.delivered_tag_id],
            MessageStatus::Read => vec![self.sent_tag_id, self.delivered_tag_id, self.read_tag_id],
            MessageStatus::Failed => vec![self.failed_tag_id],
            MessageStatus::Queued | MessageStatus::Received => Vec::new(),
        };

        tags.into_iter().flatten().collect()
    }

    /// The first broadcast still to be sent that picks its contacts by this tag.
    pub async fn waiting_with_tag(tag: &Tag) -> laravel::Result<Option<Campaign>> {
        Campaign::query()
            .filter(Campaign::company_id.eq(tag.company_id) & Campaign::launched_at.is_null())
            .filter(
                Campaign::included_tags.exists_where(Tag::id.eq(tag.id))
                    | Campaign::excluded_tags.exists_where(Tag::id.eq(tag.id)),
            )
            .order_by(Campaign::id)
            .first()
            .await
    }
}

#[factory(Campaign)]
pub struct CampaignFactory;

impl CampaignFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Campaign> {
        create!(Campaign {
            company: Company::factory(),
            title: fake.sentence(),
            message_template: MessageTemplate::factory().approved(),
        })
    }
}

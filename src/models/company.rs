use laravel::auth::{Access, policy};
use laravel::console::clap;
use laravel::model::{BelongsToMany, Faker, HasMany, HasOne, IntoCreate, create, factory, join_row, model, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{
    ApiKey, AutoReply, Automation, Campaign, Chatbot, Contact, ContactImport, ContactList, Conversation, Invitation,
    MediaFile, Message, MessagePrice, MessageTemplate, QuickReply, Sequence, SmartSegment, Tag, Team, Trigger, User,
    Webhook, WhatsAppAccount,
};

/// First URL segments the app uses itself, so no company may take them as its slug.
const RESERVED_SLUGS: [&str; 15] = [
    "admin",
    "api",
    "broadcasting",
    "build",
    "forgot-password",
    "invitations",
    "login",
    "logout",
    "password",
    "register",
    "reset-password",
    "settings",
    "storage",
    "up",
    "verify-email",
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CompanyStatus {
    Active,
    Suspended,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Admin,
    Agent,
}

impl Role {
    pub fn can_manage(self) -> bool {
        matches!(self, Role::Owner | Role::Admin)
    }

    /// Whether someone with this role may give out, change or take away the other role.
    pub fn can_assign(self, other: Role) -> bool {
        self == Role::Owner || self == Role::Admin && other != Role::Owner
    }
}

/// Which chats an agent may see. Owners and admins always see every chat.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ChatAccess {
    All,
    /// Their own chats and those of the teams they are in.
    Teams,
    Own,
}

/// A tenant: every contact, template, broadcast and conversation belongs to exactly one company.
#[model(route_key = "slug")]
pub struct Company {
    pub id: i64,
    pub name: String,
    pub slug: String,
    #[default]
    pub status: CompanyStatus,
    /// Template messages the company may send in any 24 hours.
    #[default]
    pub daily_template_limit: i64,
    /// The IANA name, such as `Asia/Kolkata`, of the timezone its broadcasts are scheduled in.
    #[default]
    pub timezone: String,
    /// What its message prices are in, such as `INR`, once it has entered any.
    pub currency: Option<String>,
    /// When the last message of its broadcasts is due, so the next broadcast starts after it.
    pub broadcasting_until: Option<Timestamp>,
    /// The same for the messages of its sequences, which don't wait for a long broadcast to end.
    pub sequencing_until: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub users: BelongsToMany<User, Membership>,
    #[has_many]
    pub invitations: HasMany<Invitation>,
    #[has_one]
    pub whatsapp_account: HasOne<Option<WhatsAppAccount>>,
    #[has_many]
    pub contacts: HasMany<Contact>,
    #[has_many]
    pub contact_lists: HasMany<ContactList>,
    #[has_many]
    pub contact_imports: HasMany<ContactImport>,
    #[has_many]
    pub smart_segments: HasMany<SmartSegment>,
    #[has_many]
    pub tags: HasMany<Tag>,
    #[has_many]
    pub message_templates: HasMany<MessageTemplate>,
    #[has_many]
    pub campaigns: HasMany<Campaign>,
    #[has_many]
    pub messages: HasMany<Message>,
    #[has_many]
    pub message_prices: HasMany<MessagePrice>,
    #[has_many]
    pub conversations: HasMany<Conversation>,
    #[has_many]
    pub auto_replies: HasMany<AutoReply>,
    #[has_many]
    pub automations: HasMany<Automation>,
    #[has_many]
    pub chatbots: HasMany<Chatbot>,
    #[has_many]
    pub api_keys: HasMany<ApiKey>,
    #[has_many]
    pub triggers: HasMany<Trigger>,
    #[has_many]
    pub webhooks: HasMany<Webhook>,
    #[has_many]
    pub quick_replies: HasMany<QuickReply>,
    #[has_many]
    pub teams: HasMany<Team>,
    #[has_many]
    pub media_files: HasMany<MediaFile>,
    #[has_many]
    pub sequences: HasMany<Sequence>,
}

impl Company {
    /// Makes others who lock the same company wait until the transaction ends. PostgreSQL also locks a company a little
    /// for every new message or contact. An update gets along with that, but with `lock_for_update` two transactions
    /// that each saved something first would wait for each other.
    pub async fn lock(id: i64) -> laravel::Result<Company> {
        update!(Company::query().filter(Company::id.eq(id)) {
            updated_at: laravel::now()
        })
        .await?;

        Company::find_or_fail(id).await
    }

    pub fn is_suspended(&self) -> bool {
        self.status == CompanyStatus::Suspended
    }

    pub fn is_reserved_slug(slug: &str) -> bool {
        RESERVED_SLUGS.contains(&slug)
    }
}

#[join_row(table = "memberships")]
pub struct Membership {
    pub role: Role,
    #[default]
    pub chat_access: ChatAccess,
    /// How long a chat may stay unread before this member gets an email, or `None` for no emails.
    pub unread_email_minutes: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Membership {
    /// The chats this member may see, whatever is saved for a manager.
    pub fn visible_chats(&self) -> ChatAccess {
        if self.role.can_manage() {
            ChatAccess::All
        } else {
            self.chat_access
        }
    }
}

pub struct CompanyPolicy;

#[policy]
impl CompanyPolicy {
    pub async fn view(user: &User, company: &Company) -> laravel::Result<Access> {
        Ok(match user.role_in(company).await? {
            None => Access::deny_as_not_found(),
            Some(_) if company.is_suspended() => Access::deny("This company is suspended."),
            Some(_) => Access::allow(),
        })
    }

    pub async fn manage(user: &User, company: &Company) -> laravel::Result<bool> {
        Ok(user.role_in(company).await?.is_some_and(Role::can_manage))
    }

    pub async fn connect_whatsapp(user: &User, company: &Company) -> laravel::Result<bool> {
        Ok(user.role_in(company).await? == Some(Role::Owner))
    }
}

#[factory(Company)]
pub struct CompanyFactory;

impl CompanyFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Company> {
        let name = fake.unique().company();

        create!(Company {
            slug: name.slug(),
            name,
        })
    }

    pub fn suspended(self) -> Self {
        self.state(|company, _| company.status(CompanyStatus::Suspended))
    }
}

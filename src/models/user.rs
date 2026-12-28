use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken};
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, joined, model};
use laravel::time::Timestamp;

use crate::models::{Company, CompanyStatus, Membership, Role};

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    /// May manage every company at `/admin`. Only the `users:super-admin` command sets it, and pages that list a team
    /// must not reveal it.
    #[default]
    #[serde(skip)]
    pub is_super_admin: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub companies: BelongsToMany<Company, Membership>,
}

impl User {
    /// Where the user lands after signing in.
    pub async fn home_company(&self) -> laravel::Result<Option<Company>> {
        self.companies()
            .query()
            .filter(Company::status.eq(CompanyStatus::Active))
            .order_by(Company::id)
            .first()
            .await
    }

    pub async fn role_in(&self, company: &Company) -> laravel::Result<Option<Role>> {
        let company = self.companies().joined().find(company.id).await?;

        Ok(company.map(|company| company.join.role))
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn member_of(self, company: &Company, role: Role) -> Self {
        let company_id = company.id;

        self.after_creating(move |user| async move {
            user.companies()
                .attach((company_id, joined!(Membership { role })))
                .await?;

            Ok(())
        })
    }

    pub fn super_admin(self) -> Self {
        self.state(|user, _| user.is_super_admin(true))
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}

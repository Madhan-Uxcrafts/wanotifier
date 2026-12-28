use laravel::console::{Console, command};
use laravel::db;
use laravel::model::{FoundOrCreated, create, joined};
use laravel::prelude::*;

use crate::models::{Company, Membership, Role, User};

/// Create a login for a team member.
#[command("users:create")]
pub async fn create_user(
    /// The team member's name.
    name: String,
    /// The email address they sign in with.
    email: String,
    /// The company they work for, which is created if it is new.
    company: String,
    /// What they may do there. A new company's first member is its owner, and later members are agents.
    #[arg(long, value_enum)]
    role: Option<Role>,
    console: &mut Console,
) -> laravel::Result<()> {
    let email = email.to_lowercase();

    if User::query().filter(User::email.eq(&email)).exists().await? {
        console.error(format!("A user with the email `{email}` already exists."));

        return Ok(());
    }

    let slug = company.ascii().slug();
    if slug.is_empty() {
        console.error("The company name needs at least one letter or number.");

        return Ok(());
    }
    if Company::is_reserved_slug(&slug) {
        console.error(format!(
            "The app uses the address `/{slug}` itself, so choose another company name."
        ));

        return Ok(());
    }

    let password = console
        .password("Choose a password")
        .required(true)
        .validate(|password: &String| {
            if password.len() >= 8 {
                Ok(())
            } else {
                Err("Use at least eight characters.")
            }
        })
        .await?;

    let company = db::transaction(async |_| {
        let company = Company::first_or_create(Company::slug.eq(&slug), create!(Company { name: &company, .. }))
            .found_or_created()
            .await?;
        let role = role.unwrap_or(match &company {
            FoundOrCreated::Created(_) => Role::Owner,
            FoundOrCreated::Found(_) => Role::Agent,
        });
        let company = company.into_model();

        let user = create!(User {
            name: &name,
            email: &email,
            email_verified_at: laravel::now(),
            password: &password,
        })
        .await?;
        company.users().attach((&user, joined!(Membership { role }))).await?;

        Ok(company)
    })
    .await?;

    console.info(format!("{name} can now sign in as {email} for {}.", company.name));

    Ok(())
}

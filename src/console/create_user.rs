use laravel::console::{Console, command};
use laravel::db;
use laravel::model::{create, joined};
use laravel::prelude::*;

use crate::models::{Company, Membership, Role, User};

/// Create a login for a team member.
#[command("users:create")]
pub async fn create_user(
    /// The team member's name.
    name: String,
    /// The email address they sign in with.
    email: String,
    /// The name of the new company they work for, or with `--join` the address of an existing one.
    company: String,
    /// What they may do there. A new company's first member is its owner, and later members are agents.
    #[arg(long, value_enum)]
    role: Option<Role>,
    /// Add them to the existing company at this address, such as `acme-traders`.
    #[arg(long)]
    join: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let email = email.to_lowercase();

    if User::query().filter(User::email.eq(&email)).exists().await? {
        console.error(format!("A user with the email `{email}` already exists."));

        return Ok(());
    }

    let slug = if join { company.clone() } else { company.ascii().slug() };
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

    let existing = Company::first_where(Company::slug.eq(&slug)).await?;
    if join && existing.is_none() {
        console.error(format!("There is no company at `/{slug}`."));

        return Ok(());
    }
    // Anyone can sign up, so a company with this name may belong to someone else...
    if let Some(existing) = existing.as_ref().filter(|_| !join) {
        console.error(format!(
            "`{}` already uses the address `/{slug}`. To add this person to it, run `users:create` with `{slug} --join`.",
            existing.name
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
        let (company, role) = match existing {
            Some(company) => (company, role.unwrap_or(Role::Agent)),
            None => (
                create!(Company {
                    name: &company,
                    slug: &slug
                })
                .await?,
                role.unwrap_or(Role::Owner),
            ),
        };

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

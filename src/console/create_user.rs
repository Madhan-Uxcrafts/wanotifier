use laravel::console::{Console, command};
use laravel::model::create;

use crate::models::User;

/// Create a login for a team member.
#[command("users:create")]
pub async fn create_user(
    /// The team member's name.
    name: String,
    /// The email address they sign in with.
    email: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let email = email.to_lowercase();

    if User::query().filter(User::email.eq(&email)).exists().await? {
        console.error(format!("A user with the email `{email}` already exists."));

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

    create!(User {
        name: &name,
        email: &email,
        password: &password
    })
    .await?;

    console.info(format!("{name} can now sign in as {email}."));

    Ok(())
}

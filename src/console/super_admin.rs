use laravel::console::{Console, command};
use laravel::model::{create, update};

use crate::console::choose_password;
use crate::models::User;

/// Let someone manage every company at `/admin`, or take that away again. Offers to create their account if they
/// don't have one.
#[command("users:super-admin")]
pub async fn super_admin(
    /// The email address they sign in with.
    email: String,
    /// Take the access away.
    #[arg(long)]
    revoke: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let email = email.to_lowercase();

    let Some(mut user) = User::first_where(User::email.eq(&email)).await? else {
        console.error(format!("There is no user with the email `{email}`."));

        if !revoke
            && console
                .confirm("Create a super admin with this email?")
                .default(false)
                .await?
        {
            create_super_admin(&email, console).await?;
        }

        return Ok(());
    };

    update!(user {
        is_super_admin: !revoke
    })
    .await?;

    console.info(if revoke {
        format!("{} is no longer a super admin.", user.name)
    } else {
        format!("{} can now manage every company at `/admin`.", user.name)
    });

    Ok(())
}

/// They belong to no company, so they sign in straight to `/admin`.
async fn create_super_admin(email: &str, console: &mut Console) -> laravel::Result<()> {
    let name: String = console.ask("What is their name?").required(true).await?;
    let password = choose_password(console).await?;

    create!(User {
        name: name.trim(),
        email,
        email_verified_at: laravel::now(),
        password: &password,
        is_super_admin: true,
    })
    .await?;

    console.info(format!(
        "{name} can now sign in as {email} and manage every company at `/admin`."
    ));

    Ok(())
}

use laravel::console::{Console, command};
use laravel::model::update;

use crate::models::User;

/// Let someone manage every company at `/admin`, or take that away again.
#[command("users:super-admin")]
pub async fn super_admin(
    /// The email address they sign in with.
    email: String,
    /// Take the access away.
    #[arg(long)]
    revoke: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let Some(mut user) = User::first_where(User::email.eq(email.to_lowercase())).await? else {
        console.error(format!("There is no user with the email `{email}`."));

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

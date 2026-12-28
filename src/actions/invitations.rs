use laravel::db;
use laravel::model::{joined, update};

use crate::models::{Invitation, Membership, User};

/// Uses up the invitation and adds the user to its company. Someone who already joined keeps their role.
pub async fn accept(invitation: &Invitation, user: &mut User) -> laravel::Result<()> {
    db::transaction(async |_| {
        let used = Invitation::query()
            .filter(Invitation::id.eq(invitation.id))
            .filter(Invitation::token_hash.eq(&invitation.token_hash))
            .delete()
            .await?;
        laravel::abort_if(used == 0, 404)?;

        if user.role_in(&invitation.company).await?.is_none() {
            invitation
                .company
                .users()
                .attach((&*user, joined!(Membership { role: invitation.role })))
                .await?;
        }

        // Only the owner of the inbox has the link, so it proves the address as well as a verification email...
        if user.email_verified_at.is_none() {
            update!(user {
                email_verified_at: laravel::now()
            })
            .await?;
        }

        Ok(())
    })
    .await
}

use laravel::db::{self, Transaction};

// Everyone so far was added by an administrator, and would otherwise be locked out until they verify.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    db::query!(tx, "UPDATE users SET email_verified_at = created_at WHERE email_verified_at IS NULL")
        .update()
        .await?;

    Ok(())
}

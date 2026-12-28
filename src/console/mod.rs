mod create_user;
mod inspire;
mod limit_company;
mod super_admin;

use laravel::console::Console;
use laravel::schedule::{self, Schedule};

use crate::actions::logs;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule.call(logs::prune).daily();
}

async fn choose_password(console: &mut Console) -> laravel::Result<String> {
    Ok(console
        .password("Choose a password")
        .required(true)
        .validate(|password: &String| {
            if password.len() >= 8 {
                Ok(())
            } else {
                Err("Use at least eight characters.")
            }
        })
        .await?)
}

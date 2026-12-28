mod create_user;
mod inspire;
mod limit_company;
mod super_admin;

use laravel::console::Console;
use laravel::schedule::{self, Schedule};

use crate::actions::{campaign_retries, campaign_summaries, campaigns, chatbots, logs};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule.call(logs::prune).daily();
    schedule
        .call(run_broadcasts)
        .name("run-broadcasts")
        .every_minute()
        .on_one_runner();
    schedule
        .call(run_chatbots)
        .name("run-chatbots")
        .every_minute()
        .on_one_runner();
}

/// Moves on the bot conversations whose pause or question has ended. It may run twice at once, or late, as well.
pub async fn run_chatbots() -> laravel::Result<()> {
    for step in [chatbots::wake_due().await, chatbots::send_forgotten().await] {
        if let Err(error) = step {
            laravel::report(error);
        }
    }

    Ok(())
}

/// Starts scheduled broadcasts, retries failed messages and sends summaries. Each step checks the database for what is
/// due, so running it twice at once, or late, does nothing twice.
pub async fn run_broadcasts() -> laravel::Result<()> {
    for step in [
        campaigns::launch_due().await,
        campaigns::queue_forgotten().await,
        campaign_retries::retry_due().await,
        campaign_summaries::send_due().await,
    ] {
        if let Err(error) = step {
            laravel::report(error);
        }
    }

    Ok(())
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

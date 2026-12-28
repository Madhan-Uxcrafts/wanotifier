mod create_user;
mod inspire;
mod limit_company;
mod super_admin;

use laravel::console::Console;
use laravel::schedule::{self, Schedule};

use crate::actions::{
    automations, campaign_retries, campaign_summaries, campaigns, chatbots, logs, sequence_sending, unread_notices,
};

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
        .call(automations::send_slow_replies)
        .name("send-slow-replies")
        .every_minute()
        .on_one_runner();
    schedule
        .call(unread_notices::send_due)
        .name("send-unread-notices")
        .every_minute()
        .on_one_runner();
    schedule
        .call(run_sequences)
        .name("run-sequences")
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

/// Sends the sequence messages that are due. Like broadcasts, running it twice at once, or late, does nothing twice.
pub async fn run_sequences() -> laravel::Result<()> {
    for step in [
        sequence_sending::queue_forgotten().await,
        sequence_sending::send_due().await,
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

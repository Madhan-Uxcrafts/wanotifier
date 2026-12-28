use laravel::console::{Console, command};
use laravel::model::update;

use crate::models::Company;

/// Set how many template messages a company may send in any 24 hours.
#[command("companies:limit")]
pub async fn limit_company(
    /// The company's address, such as `acme-traders`.
    slug: String,
    /// The number of messages. WhatsApp has its own limit for each number, so don't set more than that.
    #[arg(value_parser = laravel::console::clap::value_parser!(i64).range(0..))]
    messages: i64,
    console: &mut Console,
) -> laravel::Result<()> {
    let Some(mut company) = Company::first_where(Company::slug.eq(&slug)).await? else {
        console.error(format!("There is no company at `/{slug}`."));

        return Ok(());
    };

    update!(company {
        daily_template_limit: messages
    })
    .await?;

    console.info(format!(
        "{} can now send {messages} template messages in any 24 hours.",
        company.name
    ));

    Ok(())
}

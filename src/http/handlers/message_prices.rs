use std::collections::HashSet;

use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use crate::actions::reports::prices::{CATEGORIES, amount, millionths};
use crate::models::{Company, MessagePrice};

#[laravel::input]
#[validate(authenticated)]
pub struct PriceForm {
    #[transform(uppercase)]
    #[validate(regex(r"\A[A-Z]{3}\z").message("Enter the three letters of a currency, such as INR or USD."))]
    currency: Option<String>,
    #[serde(default)]
    #[validate(max_items(500))]
    prices: Vec<PriceInput>,
}

#[laravel::input]
pub struct PriceInput {
    #[validate(required, max_length(40))]
    category: String,
    /// Left out for the price that applies to all other countries.
    #[validate(regex(r"\A[1-9][0-9]{0,2}\z"))]
    calling_code: Option<String>,
    #[validate(required, max_length(20))]
    amount: String,
}

pub async fn edit(company: Company) -> laravel::Result<Page> {
    let prices = company.message_prices().order_by(MessagePrice::id).get().await?;
    let prices: Vec<_> = prices
        .iter()
        .map(|price| {
            json!({
                "category": price.category,
                "calling_code": price.calling_code,
                "amount": amount(price.millionths),
            })
        })
        .collect();
    let categories: Vec<_> = CATEGORIES
        .iter()
        .map(|(name, label)| json!({ "name": name, "label": label }))
        .collect();

    Ok(inertia::render(
        "Reports/Prices",
        props! { currency => company.currency, prices, categories },
    ))
}

/// Replaces all of the company's prices with the ones in the form.
pub async fn update(mut company: Company, Valid(input): Valid<PriceForm>) -> laravel::Result<Redirect> {
    if input.currency.is_none() && !input.prices.is_empty() {
        invalid!(currency => "Enter the currency of your prices.");
    }

    let mut seen = HashSet::new();
    let mut prices = Vec::new();
    for (index, price) in input.prices.into_iter().enumerate() {
        let calling_code = price.calling_code.unwrap_or_default();
        if !CATEGORIES.iter().any(|(name, _)| *name == price.category) {
            invalid!(format!("prices.{index}.category") => "Choose a category from the list.");
        }
        let Some(millionths) = millionths(price.amount.trim()) else {
            invalid!(format!("prices.{index}.amount") => "Enter a number such as 0.0107, with at most 6 decimals.");
        };
        if !seen.insert((price.category.clone(), calling_code.clone())) {
            invalid!(format!("prices.{index}.category") => "There is already a price for this category and country.");
        }

        prices.push((price.category, calling_code, millionths));
    }

    db::transaction(async |_| {
        // Two people saving at once must not end up with a mix of both...
        update!(company {
            currency: input.currency
        })
        .await?;
        Company::query()
            .filter(Company::id.eq(company.id))
            .lock_for_update()
            .first_or_fail()
            .await?;
        company.message_prices().delete().await?;
        for (category, calling_code, millionths) in prices {
            create!(MessagePrice {
                company: &company,
                category,
                calling_code,
                millionths,
            })
            .await?;
        }

        Ok(())
    })
    .await?;

    inertia::flash("success", "Prices saved.")?;

    Ok(redirect!(edit, &company))
}

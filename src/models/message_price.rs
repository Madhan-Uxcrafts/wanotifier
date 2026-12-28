use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::Company;

/// What a company says it pays Meta for one delivered message, since Meta doesn't report amounts.
#[model]
pub struct MessagePrice {
    pub id: i64,
    pub company_id: i64,
    /// Meta's name for the kind of message, such as `marketing`.
    pub category: String,
    /// The recipients it is for, or empty for all countries without a price of their own.
    pub calling_code: String,
    /// In millionths of the company's currency, so that sums stay exact.
    pub millionths: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
}

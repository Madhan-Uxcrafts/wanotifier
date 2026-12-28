use std::collections::HashMap;

use crate::models::Company;

/// Meta's names for the kinds of message it charges for, with ours.
pub const CATEGORIES: [(&str, &str); 6] = [
    ("marketing", "Marketing"),
    ("marketing_lite", "Marketing (Marketing Messages API)"),
    ("utility", "Utility"),
    ("authentication", "Authentication"),
    ("authentication_international", "Authentication, international"),
    ("service", "Service"),
];

const TWO_DIGIT_CODES: [&str; 44] = [
    "20", "27", "30", "31", "32", "33", "34", "36", "39", "40", "41", "43", "44", "45", "46", "47", "48", "49", "51",
    "52", "53", "54", "55", "56", "57", "58", "60", "61", "62", "63", "64", "65", "66", "81", "82", "84", "86", "90",
    "91", "92", "93", "94", "95", "98",
];

/// The country code at the start of an international number. No code is the start of another, so its first digits
/// settle how long it is.
pub fn calling_code(phone: &str) -> Option<String> {
    let length = match phone.get(..2)? {
        start if start.starts_with(['1', '7']) => 1,
        start if TWO_DIGIT_CODES.contains(&start) => 2,
        _ => 3,
    };

    phone.get(..length).map(str::to_owned)
}

/// Our name for one of Meta's categories, or Meta's own name when it's one we don't know.
pub fn category_label(category: Option<&str>) -> String {
    let Some(category) = category else {
        return "Not reported by Meta".to_owned();
    };

    CATEGORIES
        .iter()
        .find(|(name, _)| *name == category)
        .map_or_else(|| category.replace('_', " "), |(_, label)| (*label).to_owned())
}

/// What the company entered for each category and country, in millionths of its currency.
#[derive(Default)]
pub struct Prices(HashMap<(String, String), i64>);

impl Prices {
    pub async fn of(company: &Company) -> laravel::Result<Self> {
        let prices = company.message_prices().get().await?;

        Ok(Prices(
            prices
                .into_iter()
                .map(|price| ((price.category, price.calling_code), price.millionths))
                .collect(),
        ))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The price for the country, or else the one for all other countries.
    pub fn find(&self, category: &str, calling_code: Option<&str>) -> Option<i64> {
        let price = |code: &str| self.0.get(&(category.to_owned(), code.to_owned())).copied();

        calling_code.and_then(price).or_else(|| price(""))
    }
}

/// Reads an amount such as `0.0107` exactly, in millionths.
pub fn millionths(amount: &str) -> Option<i64> {
    let (whole, fraction) = amount.split_once('.').unwrap_or((amount, ""));
    let is_number = |digits: &str| digits.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || whole.len() > 9 || fraction.len() > 6 || !is_number(whole) || !is_number(fraction) {
        return None;
    }

    format!("{whole}{fraction:0<6}").parse().ok()
}

/// Writes millionths as a plain number, such as `0.0107`.
pub fn amount(millionths: i64) -> String {
    let fraction = format!("{:06}", millionths % 1_000_000);
    let fraction = fraction.trim_end_matches('0');

    format!("{}.{fraction:0<2}", millionths / 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn country_codes_have_one_to_three_digits() {
        for (phone, code) in [
            ("14155550123", "1"),
            ("77011234567", "7"),
            ("919876543210", "91"),
            ("971501234567", "971"),
            ("447700900123", "44"),
            ("358401234567", "358"),
        ] {
            assert_eq!(calling_code(phone).as_deref(), Some(code), "{phone}");
        }
        assert_eq!(calling_code(""), None);
    }

    #[test]
    fn amounts_keep_every_digit() {
        for (text, number, written) in [
            ("0.0107", 10_700, "0.0107"),
            ("1", 1_000_000, "1.00"),
            ("0.784600", 784_600, "0.7846"),
            ("12.5", 12_500_000, "12.50"),
        ] {
            assert_eq!(millionths(text), Some(number));
            assert_eq!(amount(number), written);
        }
        for text in ["", ".5", "-1", "1,5", "1e3", "0.1234567", "12345678901"] {
            assert_eq!(millionths(text), None, "{text}");
        }
    }
}

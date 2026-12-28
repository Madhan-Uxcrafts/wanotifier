use laravel::model::{create, joined};
use laravel::prelude::*;
use laravel::str;

use crate::models::{Company, Membership, Role, User};

/// Creates a company with a free address, owned by the user.
pub async fn found(name: &str, owner: &User) -> laravel::Result<Company> {
    let company = create!(Company {
        name,
        slug: free_slug(name).await?
    })
    .await?;
    company
        .users()
        .attach((owner, joined!(Membership { role: Role::Owner })))
        .await?;

    Ok(company)
}

async fn free_slug(name: &str) -> laravel::Result<String> {
    let slug = name.ascii().slug();
    let base = if slug.is_empty() { "company".to_owned() } else { slug };
    let mut slug = base.clone();

    while Company::is_reserved_slug(&slug) || Company::query().filter(Company::slug.eq(&slug)).exists().await? {
        slug = format!("{base}-{}", str::random(5).to_lowercase());
    }

    Ok(slug)
}

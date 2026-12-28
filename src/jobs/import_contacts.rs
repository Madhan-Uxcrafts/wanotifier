use laravel::model::update;
use laravel::queue::{Queueable, job};

use crate::actions::contact_imports;
use crate::models::{ContactImport, ImportStatus};

/// Adds the contacts of an uploaded CSV file once its columns are mapped.
#[derive(Queueable)]
pub struct ImportContacts {
    pub contact_import: ContactImport,
}

#[job(name = "contacts.import", timeout = 30.minutes())]
impl ImportContacts {
    async fn handle(self) -> laravel::Result<()> {
        contact_imports::run(self.contact_import).await
    }

    async fn failed(self, _error: &laravel::Error) -> laravel::Result<()> {
        let mut import = self.contact_import;

        update!(import {
            status: ImportStatus::Failed,
            finished_at: laravel::now()
        })
        .await?;

        Ok(())
    }
}

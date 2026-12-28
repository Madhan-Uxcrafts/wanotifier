use laravel::model::ModelList;
use laravel::queue::{Queueable, job};
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;

use crate::actions::sequences;
use crate::models::{Contact, Sequence, SequenceEnrollment};

/// Adds everyone who already meets a sequence's start rules, which only react to changes by themselves.
#[derive(Queueable)]
pub struct EnrollMatching {
    pub sequence: Sequence,
    /// Nobody who joined since is added, so running it again after an interruption adds nobody twice.
    pub asked_at: Timestamp,
}

#[job(name = "sequences.enroll-matching", tries = 5, timeout = 10.minutes())]
impl EnrollMatching {
    async fn handle(self) -> laravel::Result<()> {
        if !self.sequence.active {
            return Ok(());
        }

        let joined_since =
            SequenceEnrollment::sequence_id.eq(self.sequence.id) & SequenceEnrollment::created_at.ge(self.asked_at);
        let mut pages = sequences::waiting_outside(&self.sequence)
            .doesnt_have_where(Contact::sequence_enrollments, joined_since)
            .chunk_by_id(500);

        while let Some(contacts) = pages.try_next().await? {
            sequences::enroll(&self.sequence, &contacts.keys()).await?;
        }

        Ok(())
    }
}

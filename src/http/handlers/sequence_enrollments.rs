use laravel::inertia;
use laravel::prelude::*;

use crate::actions::sequences;
use crate::http::handlers::sequences::show;
use crate::jobs::EnrollMatching;
use crate::models::{Company, Sequence, SequenceEnrollment, StopReason};

/// Adds everyone who already meets the start rules.
pub async fn store(company: Company, sequence: Sequence) -> laravel::Result<Redirect> {
    if !sequence.active {
        inertia::flash("error", "Switch the sequence on before you add people.")?;
        return Ok(redirect!(show, &company, &sequence));
    }

    let count = sequences::waiting_outside(&sequence).count().await?;
    if count == 0 {
        inertia::flash("error", "Nobody else meets the start rules now.")?;
        return Ok(redirect!(show, &company, &sequence));
    }

    EnrollMatching {
        sequence: sequence.clone(),
        asked_at: laravel::now().timestamp(),
    }
    .dispatch()
    .await?;

    let noun = if count == 1 { "contact" } else { "contacts" };
    inertia::flash(
        "success",
        format!("Adding {count} {noun}. They appear here in a moment."),
    )?;

    Ok(redirect!(show, &company, &sequence))
}

/// Takes one person out.
pub async fn destroy(sequence_enrollment: SequenceEnrollment) -> laravel::Result<Redirect> {
    let enrollment = SequenceEnrollment::query().filter(SequenceEnrollment::id.eq(sequence_enrollment.id));

    if sequences::stop(enrollment, StopReason::Removed).await? == 1 {
        inertia::flash("success", "Contact removed from the sequence.")?;
    } else {
        inertia::flash("error", "This contact is no longer in the sequence.")?;
    }

    Ok(Redirect::back())
}

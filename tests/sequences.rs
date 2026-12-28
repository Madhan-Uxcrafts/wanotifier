use app::actions::sequences::{change, plan_company_again};
use app::actions::{outgoing_webhooks, sequence_sending, sequences, webhooks};
use app::console::run_sequences;
use app::jobs::{EnrollMatching, SendMessage};
use app::models::{
    ApiKey, Campaign, Company, CompanyStatus, Contact, ContactAttribute, ContactImport, ContactList, Direction,
    EnrollmentStatus, Message, MessageStatus, MessageTemplate, Role, RuleJoin, SegmentCondition, SegmentField,
    SegmentOperator, Sequence, SequenceEnrollment, SequenceRules, SequenceStep, StopReason, Tag, TemplateSend,
    TemplateStatus, User, WaitUnit, Webhook, WhatsAppAccount,
};
use laravel::http::client::{self, Attachment};
use laravel::model::{create, update};
use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

const NEVER: SegmentOperator = SegmentOperator::NotEquals;
const IS: SegmentOperator = SegmentOperator::Equals;

async fn company() -> laravel::Result<Company> {
    let company = Company::factory().create().await?;
    WhatsAppAccount::factory().recycle(&company).create().await?;

    Ok(company)
}

fn tag_rule(tag: &Tag, operator: SegmentOperator) -> SegmentCondition {
    SegmentCondition {
        field: SegmentField::Tag,
        attribute: None,
        operator,
        value: tag.id.to_string(),
    }
}

fn list_rule(list: &ContactList, operator: SegmentOperator) -> SegmentCondition {
    SegmentCondition {
        field: SegmentField::List,
        attribute: None,
        operator,
        value: list.id.to_string(),
    }
}

fn attribute_rule(name: &str, operator: SegmentOperator, value: &str) -> SegmentCondition {
    SegmentCondition {
        field: SegmentField::Attribute,
        attribute: Some(name.to_owned()),
        operator,
        value: value.to_owned(),
    }
}

fn any(conditions: Vec<SegmentCondition>) -> SequenceRules {
    SequenceRules {
        joined_by: RuleJoin::Any,
        conditions,
    }
}

fn all(conditions: Vec<SegmentCondition>) -> SequenceRules {
    SequenceRules {
        joined_by: RuleJoin::All,
        conditions,
    }
}

/// An active sequence that starts with the tag, and sends its steps a day after each other.
async fn sequence(company: &Company, tag: &Tag, steps: i32) -> laravel::Result<Sequence> {
    let sequence = create!(Sequence::factory() { start_rules: any(vec![tag_rule(tag, IS)]) })
        .recycle(company)
        .await?;
    for position in 0..steps {
        add_step(company, &sequence, position).await?;
    }

    Ok(sequence)
}

async fn add_step(company: &Company, sequence: &Sequence, position: i32) -> laravel::Result<SequenceStep> {
    create!(SequenceStep::factory() { position })
        .recycle(company)
        .recycle(sequence)
        .await
}

async fn tag(company: &Company) -> laravel::Result<Tag> {
    Tag::factory().recycle(company).create().await
}

async fn contact(company: &Company) -> laravel::Result<Contact> {
    Contact::factory().recycle(company).create().await
}

/// Gives the contact exactly these tags, as the contact's page does.
async fn set_tags(app: &Application, company: &Company, contact: &Contact, tags: &[&Tag]) -> laravel::Result<()> {
    let user = User::factory().member_of(company, Role::Admin).create().await?;
    let contact = Contact::find_or_fail(contact.id).await?;
    let tag_ids: Vec<i64> = tags.iter().map(|tag| tag.id).collect();
    app.put(format!("/{}/contacts/{}", company.slug, contact.id))
        .acting_as(&user)
        .json(json!({
            "first_name": contact.name,
            "phone": contact.phone,
            "subscribed": contact.subscribed,
            "tag_ids": tag_ids,
        }))
        .await
        .assert_redirect();

    Ok(())
}

async fn unsubscribe(contact: &Contact) -> laravel::Result<()> {
    outgoing_webhooks::contact_changes(contact.company_id, &[contact.id], async {
        update!(Contact::query().filter(Contact::id.eq(contact.id)) { subscribed: false }).await
    })
    .await?;

    Ok(())
}

async fn enrollment(contact: &Contact) -> laravel::Result<SequenceEnrollment> {
    SequenceEnrollment::query()
        .filter(SequenceEnrollment::contact_id.eq(contact.id))
        .order_by(SequenceEnrollment::id.desc())
        .first_or_fail()
        .await
}

async fn sent_steps(contact: &Contact) -> laravel::Result<Vec<Option<i64>>> {
    Message::query()
        .filter(Message::contact_id.eq(contact.id) & Message::sequence_step_id.is_not_null())
        .order_by(Message::id)
        .pluck(Message::sequence_step_id)
        .await
}

#[laravel::test]
async fn a_contact_gets_each_message_once_and_then_finishes(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = company().await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 2).await?;
    let contact = contact(&company).await?;
    set_tags(&app, &company, &contact, &[&tag]).await?;

    run_sequences().await?;
    app.assert_database_count("messages", 0).await;

    app.travel(25.hours());
    let (first, second) = tokio::join!(sequence_sending::send_due(), sequence_sending::send_due());
    first?;
    second?;
    run_sequences().await?;
    queue.assert_pushed_times::<SendMessage>(1);
    let message = Message::query().first_or_fail().await?;
    assert_eq!(message.template_params.to_vec(), [contact.first_name()]);
    assert_eq!(message.status, MessageStatus::Queued);

    app.travel(25.hours());
    run_sequences().await?;
    let steps = sequences::current_steps(&sequence).await?;
    assert_eq!(sent_steps(&contact).await?, [Some(steps[0].id), Some(steps[1].id)]);
    assert_eq!(enrollment(&contact).await?.status, EnrollmentStatus::Finished);
    assert_eq!(TemplateSend::query().sum(TemplateSend::messages).await?, Some(2));

    app.travel(100.hours());
    sequence_sending::send_due().await?;
    app.assert_database_count("messages", 2).await;

    Ok(())
}

#[laravel::test]
async fn a_message_without_a_wait_goes_out_while_the_clock_runs(_app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = company().await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 1).await?;
    update!(sequence.sequence_steps() { wait_amount: 0 }).await?;
    sequences::enroll(&sequence, &[contact(&company).await?.id]).await?;

    run_sequences().await?;
    queue.assert_pushed_times::<SendMessage>(1);

    Ok(())
}

#[laravel::test]
async fn rules_react_to_a_change_and_not_to_what_was_there(app: Application) -> laravel::Result<()> {
    let company = company().await?;
    let (first, second, lost) = (tag(&company).await?, tag(&company).await?, tag(&company).await?);
    let either = sequence(&company, &first, 1).await?;
    update!(Sequence::query().filter(Sequence::id.eq(either.id)) {
        start_rules: any(vec![tag_rule(&first, IS), tag_rule(&lost, NEVER)])
    })
    .await?;
    let both = sequence(&company, &first, 1).await?;
    update!(Sequence::query().filter(Sequence::id.eq(both.id)) {
        start_rules: all(vec![tag_rule(&first, IS), tag_rule(&second, IS)])
    })
    .await?;
    let count = async |sequence: &Sequence| sequence.sequence_enrollments().count().await;

    // Never having had a tag isn't the same as losing it...
    let contact = contact(&company).await?;
    set_tags(&app, &company, &contact, &[&second]).await?;
    set_tags(&app, &company, &contact, &[&second, &lost]).await?;
    assert_eq!((count(&either).await?, count(&both).await?), (0, 0));

    set_tags(&app, &company, &contact, &[&second]).await?;
    assert_eq!((count(&either).await?, count(&both).await?), (1, 0));

    set_tags(&app, &company, &contact, &[&second, &first]).await?;
    assert_eq!((count(&either).await?, count(&both).await?), (1, 1));

    Ok(())
}

#[laravel::test]
async fn attributes_and_lists_start_sequences_for_new_contacts_too(_app: Application) -> laravel::Result<()> {
    let company = company().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let cases = [
        (attribute_rule("city", IS, "Pune"), 1),
        (attribute_rule("city", IS, "pune"), 0),
        (attribute_rule("city", NEVER, "Delhi"), 1),
        (attribute_rule("country", NEVER, "India"), 0),
        (attribute_rule("city", SegmentOperator::Contains, "UN"), 1),
        (attribute_rule("city", SegmentOperator::StartsWith, "pu"), 1),
        (attribute_rule("city", SegmentOperator::EndsWith, "pu"), 0),
        (list_rule(&list, IS), 1),
        (list_rule(&list, NEVER), 0),
    ];
    let mut sequences = Vec::new();
    for (rule, _) in &cases {
        let sequence = create!(Sequence::factory() { start_rules: any(vec![rule.clone()]) })
            .recycle(&company)
            .await?;
        add_step(&company, &sequence, 0).await?;
        sequences.push(sequence);
    }

    let contact = contact(&company).await?;
    list.contacts().attach(&contact).await?;
    create!(ContactAttribute {
        contact: &contact,
        name: "city",
        value: "Pune"
    })
    .await?;
    outgoing_webhooks::contact_created(&contact).await?;

    for (sequence, (rule, expected)) in sequences.iter().zip(&cases) {
        assert_eq!(
            sequence.sequence_enrollments().count().await?,
            *expected,
            "{:?} {:?} {}",
            rule.field,
            rule.operator,
            rule.value
        );
        // The button for those who already match agrees, except about people who are in it now...
        assert_eq!(sequences::waiting_outside(sequence).count().await?, 0);
        sequence.sequence_enrollments().delete().await?;
        assert_eq!(sequences::waiting_outside(sequence).count().await?, *expected);
    }

    Ok(())
}

#[laravel::test]
async fn stop_rules_a_reply_and_opting_out_end_it(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = company().await?;
    let (start, stop) = (tag(&company).await?, tag(&company).await?);
    let mut sequence = sequence(&company, &start, 1).await?;
    update!(sequence {
        stop_rules: any(vec![tag_rule(&stop, IS)]),
        stop_on_reply: true
    })
    .await?;
    let other = create!(Sequence::factory() { start_rules: any(vec![tag_rule(&start, IS)]) })
        .recycle(&company)
        .await?;
    add_step(&company, &other, 0).await?;
    let mut people = Contact::factory()
        .count(4)
        .recycle(&company)
        .create()
        .await?
        .into_iter();
    let mut next = || people.next().expect("there are four contacts");
    let (tagged, replied, unsubscribed, already) = (next(), next(), next(), next());
    for contact in [&tagged, &replied, &unsubscribed] {
        set_tags(&app, &company, contact, &[&start]).await?;
    }

    // Someone who meets the stop rules doesn't even start...
    set_tags(&app, &company, &already, &[&start, &stop]).await?;
    assert_eq!(
        sequence
            .sequence_enrollments()
            .filter(SequenceEnrollment::contact_id.eq(already.id))
            .count()
            .await?,
        0
    );

    set_tags(&app, &company, &tagged, &[&start, &stop]).await?;
    sequences::contact_replied(&replied).await?;
    unsubscribe(&unsubscribed).await?;

    let reasons = async |sequence: &Sequence, contact: &Contact| {
        sequence
            .sequence_enrollments()
            .filter(SequenceEnrollment::contact_id.eq(contact.id))
            .first_or_fail()
            .await
            .map(|enrollment| enrollment.stop_reason)
    };
    assert_eq!(reasons(&sequence, &tagged).await?, Some(StopReason::Rule));
    assert_eq!(reasons(&sequence, &replied).await?, Some(StopReason::Replied));
    assert_eq!(reasons(&sequence, &unsubscribed).await?, Some(StopReason::Unsubscribed));
    assert_eq!(reasons(&other, &tagged).await?, None);
    assert_eq!(reasons(&other, &replied).await?, None);
    assert_eq!(reasons(&other, &unsubscribed).await?, Some(StopReason::Unsubscribed));

    app.travel(25.hours());
    run_sequences().await?;
    queue.assert_pushed_times::<SendMessage>(3);

    Ok(())
}

#[laravel::test]
async fn everything_is_checked_again_before_a_message(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = company().await?;
    let (start, stop) = (tag(&company).await?, tag(&company).await?);
    let mut sequence = sequence(&company, &start, 1).await?;
    let mut people = Contact::factory().count(3).recycle(&company).create().await?;
    let ids: Vec<i64> = people.iter().map(|contact| contact.id).collect();
    sequences::enroll(&sequence, &ids).await?;

    // None of these go through the places that sequences listen to...
    update!(people[0] { subscribed: false }).await?;
    people[1].tags().attach(&stop).await?;
    update!(sequence {
        stop_rules: any(vec![tag_rule(&stop, IS)]),
        stop_on_reply: true
    })
    .await?;
    app.travel(1.hour());
    create!(Message {
        company: &company,
        contact: &people[2],
        direction: Direction::Inbound,
        body: "Stop writing",
        status: MessageStatus::Received,
    })
    .await?;
    app.travel(25.hours());
    run_sequences().await?;

    queue.assert_nothing_pushed();
    assert_eq!(
        enrollment(&people[0]).await?.stop_reason,
        Some(StopReason::Unsubscribed)
    );
    assert_eq!(enrollment(&people[1]).await?.stop_reason, Some(StopReason::Rule));
    assert_eq!(enrollment(&people[2]).await?.stop_reason, Some(StopReason::Replied));

    Ok(())
}

#[laravel::test]
async fn joining_again_is_a_choice_and_never_twice_at_once(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = company().await?;
    let tag = tag(&company).await?;
    let mut sequence = sequence(&company, &tag, 1).await?;
    let contact = contact(&company).await?;

    set_tags(&app, &company, &contact, &[&tag]).await?;
    assert_eq!(sequences::enroll(&sequence, &[contact.id]).await?, 0);
    app.travel(25.hours());
    run_sequences().await?;
    set_tags(&app, &company, &contact, &[]).await?;
    set_tags(&app, &company, &contact, &[&tag]).await?;
    assert_eq!(sequence.sequence_enrollments().count().await?, 1);

    update!(sequence { can_rejoin: true }).await?;
    set_tags(&app, &company, &contact, &[]).await?;
    set_tags(&app, &company, &contact, &[&tag]).await?;
    assert_eq!(sequences::enroll(&sequence, &[contact.id]).await?, 0);
    assert_eq!(sequence.sequence_enrollments().count().await?, 2);

    app.travel(25.hours());
    run_sequences().await?;
    assert_eq!(sent_steps(&contact).await?.len(), 2);

    Ok(())
}

#[laravel::test]
async fn messages_keep_to_their_days_and_hours_in_the_companys_timezone(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = company().await?;
    update!(Company::query().filter(Company::id.eq(company.id)) { timezone: "Asia/Kolkata" }).await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 1).await?;
    update!(sequence.sequence_steps() {
        wait_amount: 1,
        wait_unit: WaitUnit::Hours,
        weekdays: vec![1_i8, 2],
        send_from: "09:00",
        send_until: "10:00",
    })
    .await?;
    let contact = contact(&company).await?;

    // Tuesday 09:30 in India, so an hour later is too late for this week...
    app.travel_to("2026-12-29T04:00:00Z".parse::<Timestamp>()?);
    set_tags(&app, &company, &contact, &[&tag]).await?;
    let monday: Timestamp = "2027-01-04T03:30:00Z".parse()?;
    assert_eq!(enrollment(&contact).await?.next_send_at, Some(monday));

    // The scheduler was down until the hours were over...
    app.travel_to("2027-01-04T04:30:00Z".parse::<Timestamp>()?);
    run_sequences().await?;
    app.assert_database_count("messages", 0).await;
    assert_eq!(
        enrollment(&contact).await?.next_send_at,
        Some("2027-01-05T03:30:00Z".parse()?)
    );

    update!(Company::query().filter(Company::id.eq(company.id)) { timezone: "UTC" }).await?;
    plan_company_again(company.id).await?;
    run_sequences().await?;
    assert_eq!(
        enrollment(&contact).await?.next_send_at,
        Some("2027-01-04T09:00:00Z".parse()?)
    );

    Ok(())
}

#[laravel::test]
async fn switching_it_off_holds_everyone_in_place(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = company().await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 2).await?;
    let (contact, late) = (contact(&company).await?, contact(&company).await?);
    set_tags(&app, &company, &contact, &[&tag]).await?;

    app.travel(12.hours());
    sequences::pause(&sequence).await?;
    set_tags(&app, &company, &late, &[&tag]).await?;
    app.travel(240.hours());
    run_sequences().await?;
    queue.assert_nothing_pushed();

    // Half of the day was left when it was switched off...
    sequences::activate(&sequence).await?;
    run_sequences().await?;
    queue.assert_nothing_pushed();
    assert_eq!(sequence.sequence_enrollments().count().await?, 1);
    app.travel(11.hours());
    run_sequences().await?;
    queue.assert_nothing_pushed();
    app.travel(2.hours());
    run_sequences().await?;
    run_sequences().await?;
    queue.assert_pushed_times::<SendMessage>(1);

    Ok(())
}

#[laravel::test]
async fn people_wait_for_the_limit_the_approval_and_a_suspension(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = company().await?;
    update!(Company::query().filter(Company::id.eq(company.id)) { daily_template_limit: 2 }).await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 1).await?;
    let ids = Contact::factory().count(3).recycle(&company).create().await?.keys();
    sequences::enroll(&sequence, &ids).await?;
    app.travel(25.hours());

    let set_company =
        async |status: CompanyStatus| update!(Company::query().filter(Company::id.eq(company.id)) { status }).await;
    let set_template = async |status: TemplateStatus| update!(MessageTemplate::query() { status }).await;

    set_company(CompanyStatus::Suspended).await?;
    run_sequences().await?;
    set_company(CompanyStatus::Active).await?;
    set_template(TemplateStatus::Pending).await?;
    run_sequences().await?;
    queue.assert_nothing_pushed();

    set_template(TemplateStatus::Approved).await?;
    run_sequences().await?;
    run_sequences().await?;
    queue.assert_pushed_times::<SendMessage>(2);
    assert_eq!(
        sequence
            .sequence_enrollments()
            .filter(SequenceEnrollment::in_progress())
            .count()
            .await?,
        1
    );

    update!(Message::query() { status: MessageStatus::Sent }).await?;
    app.travel(25.hours());
    run_sequences().await?;
    queue.assert_pushed_times::<SendMessage>(3);

    Ok(())
}

#[laravel::test]
async fn edited_steps_never_repeat_a_message(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = company().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 3).await?;
    let contact = contact(&company).await?;
    set_tags(&app, &company, &contact, &[&tag]).await?;
    app.travel(25.hours());
    run_sequences().await?;

    let steps = sequences::current_steps(&sequence).await?;
    let step = |step: &SequenceStep, id: Option<i64>| {
        json!({
            "id": id,
            "wait_amount": 2,
            "wait_unit": "days",
            "message_template_id": step.message_template_id,
            "body_params": step.template_values.body_params,
        })
    };
    // The first moves down behind the third, the second is removed, and there is a new one at the end...
    app.put(format!("/{}/sequences/{}", company.slug, sequence.id))
        .acting_as(&user)
        .json(json!({
            "name": "Welcome",
            "start_rules": sequence.start_rules,
            "stop_rules": sequence.stop_rules,
            "steps": [step(&steps[2], Some(steps[2].id)), step(&steps[0], Some(steps[0].id)), step(&steps[1], None)],
        }))
        .await
        .assert_redirect_to(format!("/{}/sequences/{}", company.slug, sequence.id));

    app.travel(25.hours());
    run_sequences().await?;
    assert_eq!(sent_steps(&contact).await?.len(), 1);
    app.travel(24.hours());
    run_sequences().await?;

    let added = &sequences::current_steps(&sequence).await?[2];
    assert_eq!(sent_steps(&contact).await?, [Some(steps[0].id), Some(added.id)]);
    assert_eq!(enrollment(&contact).await?.status, EnrollmentStatus::Finished);
    assert!(SequenceStep::find_or_fail(steps[1].id).await?.removed_at.is_some());

    Ok(())
}

#[laravel::test]
async fn a_message_that_never_reached_the_queue_is_queued_again(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = company().await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 1).await?;
    let contact = contact(&company).await?;
    sequences::enroll(&sequence, &[contact.id]).await?;
    app.travel(25.hours());
    run_sequences().await?;
    queue.assert_pushed_times::<SendMessage>(1);

    app.travel(2.hours());
    run_sequences().await?;
    run_sequences().await?;
    queue.assert_pushed_times::<SendMessage>(2);
    app.assert_database_count("messages", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_queued_message_is_not_sent_to_someone_who_left(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let queue = queue::fake();
    let company = company().await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 2).await?;
    let people = Contact::factory().count(2).recycle(&company).create().await?;
    sequences::enroll(&sequence, &people.keys()).await?;
    app.travel(25.hours());
    run_sequences().await?;
    queue.assert_pushed_times::<SendMessage>(2);

    unsubscribe(&people[0]).await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let removed = enrollment(&people[1]).await?;
    app.delete(format!(
        "/{}/sequences/{}/enrollments/{}",
        company.slug, sequence.id, removed.id
    ))
    .acting_as(&user)
    .await
    .assert_redirect();
    assert_eq!(enrollment(&people[1]).await?.stop_reason, Some(StopReason::Removed));

    for message in Message::query().get().await? {
        let id = message.id;
        app.job(SendMessage { message }).await;
        assert_eq!(Message::find_or_fail(id).await?.status, MessageStatus::Failed);
    }
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn a_missing_detail_fails_one_message_and_not_the_sequence(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = company().await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 2).await?;
    let first = sequences::current_steps(&sequence).await?.remove(0);
    update!(SequenceStep::query().filter(SequenceStep::id.eq(first.id)) {
        template_values: app::models::TemplateValues::from(vec!["{city}".to_owned()])
    })
    .await?;
    let contact = contact(&company).await?;
    sequences::enroll(&sequence, &[contact.id]).await?;

    app.travel(25.hours());
    run_sequences().await?;
    queue.assert_nothing_pushed();
    assert_eq!(Message::query().first_or_fail().await?.status, MessageStatus::Failed);
    app.assert_database_count("template_sends", 0).await;

    app.travel(25.hours());
    run_sequences().await?;
    queue.assert_pushed_times::<SendMessage>(1);

    Ok(())
}

#[laravel::test]
async fn people_who_already_match_are_added_on_request(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<EnrollMatching>();
    let company = company().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 1).await?;
    let mut people = Contact::factory().count(3).recycle(&company).create().await?;
    tag.contacts().attach(&people).await?;
    update!(people[0] { subscribed: false }).await?;
    contact(&company).await?;
    let url = format!("/{}/sequences/{}", company.slug, sequence.id);

    app.get(&url)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("matching", 2);
    app.post(format!("{url}/enrollments"))
        .acting_as(&user)
        .await
        .assert_redirect();
    app.post(format!("{url}/enrollments"))
        .acting_as(&user)
        .await
        .assert_redirect();

    assert_eq!(sequence.sequence_enrollments().count().await?, 2);
    app.get(&url)
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Sequences/Show")
        .equals("matching", 0)
        .equals("counts.active", 2);
    queue.assert_nothing_pushed();

    Ok(())
}

#[laravel::test]
async fn managers_build_sequences_and_agents_only_look(app: Application) -> laravel::Result<()> {
    let company = company().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let tag = tag(&company).await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;
    let url = format!("/{}/sequences", company.slug);
    let input = json!({
        "name": "Welcome",
        "start_rules": any(vec![tag_rule(&tag, IS)]),
        "stop_rules": any(vec![]),
        "stop_on_reply": true,
        "steps": [{
            "wait_amount": 0,
            "wait_unit": "minutes",
            "weekdays": [1, 5],
            "send_from": "09:00",
            "send_until": "18:00",
            "message_template_id": template.id,
            "body_params": ["{first_name|there}"],
        }],
    });

    app.post(&url)
        .acting_as(&agent)
        .json(input.clone())
        .await
        .assert_forbidden();
    app.post(&url).acting_as(&user).json(input).await.assert_redirect();
    let sequence = Sequence::query().first_or_fail().await?;
    assert!(!sequence.active && sequence.stop_on_reply);

    let activation = format!("{url}/{}/activation", sequence.id);
    app.post(&activation).acting_as(&agent).await.assert_forbidden();
    app.post(&activation).acting_as(&user).await.assert_redirect();
    assert!(Sequence::find_or_fail(sequence.id).await?.active);
    app.delete(&activation).acting_as(&user).await.assert_redirect();
    assert!(!Sequence::find_or_fail(sequence.id).await?.active);

    update!(MessageTemplate::query() { status: TemplateStatus::Rejected }).await?;
    app.post(&activation).acting_as(&user).await.assert_redirect();
    assert!(!Sequence::find_or_fail(sequence.id).await?.active);

    for page in [url.clone(), format!("{url}/{}", sequence.id)] {
        app.get(page).acting_as(&agent).await.assert_ok();
    }
    app.get(format!("{url}/{}/edit", sequence.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Sequences/Form")
        .has_count("templates", 1);
    app.delete(format!("{url}/{}", sequence.id))
        .acting_as(&user)
        .await
        .assert_redirect_to(&url);
    app.assert_database_count("sequences", 0).await;

    Ok(())
}

#[laravel::test]
async fn mistakes_are_explained_next_to_their_step(app: Application) -> laravel::Result<()> {
    let company = company().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let tag = tag(&company).await?;
    let (approved, draft) = (
        MessageTemplate::factory().approved().recycle(&company).create().await?,
        MessageTemplate::factory().recycle(&company).create().await?,
    );
    let list = ContactList::factory().recycle(&company).create().await?;
    let mut contains = list_rule(&list, SegmentOperator::Contains);
    contains.value = list.id.to_string();
    let step = |template: &MessageTemplate, params: &[&str]| json!({ "wait_amount": 0, "wait_unit": "days", "message_template_id": template.id, "body_params": params });
    let mut early = step(&approved, &["{shoe_size}"]);
    early["send_from"] = json!("18:00");
    early["send_until"] = json!("09:00");

    app.post(format!("/{}/sequences", company.slug))
        .acting_as(&user)
        .json(json!({
            "name": "Welcome",
            "start_rules": any(vec![tag_rule(&tag, IS), contains]),
            "stop_rules": any(vec![]),
            "steps": [step(&approved, &[" "]), step(&draft, &["x"]), early],
        }))
        .await
        .assert_invalid(&[
            "start_rules.conditions.1.operator",
            "steps.0.body_params",
            "steps.1.message_template_id",
            "steps.1.wait_amount",
            "steps.2.body_params.0",
            "steps.2.send_until",
        ]);
    app.post(format!("/{}/sequences", company.slug))
        .acting_as(&user)
        .json(json!({ "name": "Welcome", "start_rules": any(vec![]), "stop_rules": any(vec![]), "steps": [step(&approved, &["x"])] }))
        .await
        .assert_invalid(&["start_rules.conditions"]);

    Ok(())
}

#[laravel::test]
async fn imports_and_the_api_start_sequences(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let company = company().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let imported = tag(&company).await?;
    let sequence = sequence(&company, &imported, 1).await?;
    let known = create!(Contact::factory() { phone: "919876543210" })
        .recycle(&company)
        .await?;
    imported.contacts().attach(&known).await?;

    let sheet = "First,Mobile\nAsha,919876543210\nRavi,919812345678\nRavi again,919812345678\n";
    app.post(format!("/{}/contact-imports", company.slug))
        .acting_as(&user)
        .attach("file", Attachment::from_data(sheet.as_bytes().to_vec(), "contacts.csv"))
        .form([
            ("contact_list_id", list.id.to_string().as_str()),
            ("tag_ids[]", imported.id.to_string().as_str()),
            ("subscribed", "1"),
        ])
        .await
        .assert_redirect();
    let import = ContactImport::query().first_or_fail().await?;
    app.put(format!("/{}/contact-imports/{}", company.slug, import.id))
        .acting_as(&user)
        .json(json!({ "mapping": ["first_name", "phone"] }))
        .await
        .assert_redirect();

    // Asha had the tag before the import...
    let ravi = Contact::first_where(Contact::phone.eq("919812345678"))
        .await?
        .expect("Ravi was imported");
    assert_eq!(
        sequence
            .sequence_enrollments()
            .pluck(SequenceEnrollment::contact_id)
            .await?,
        [ravi.id]
    );

    let token = ApiKey::generate();
    create!(ApiKey {
        company: &company,
        name: "Shop",
        token_hash: ApiKey::hash(&token),
        last_four: &token[token.len() - 4..],
    })
    .await?;
    app.post("/api/v1/contacts")
        .token(&token)
        .json(json!({ "phone": "919800000001", "name": "Mei", "tags": [imported.name] }))
        .await
        .assert_status(201);
    assert_eq!(sequence.sequence_enrollments().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn one_company_never_reaches_anothers_sequences(app: Application) -> laravel::Result<()> {
    let (ours, theirs) = (company().await?, company().await?);
    let user = User::factory().member_of(&ours, Role::Admin).create().await?;
    let their_tag = tag(&theirs).await?;
    let their_sequence = sequence(&theirs, &their_tag, 1).await?;
    let their_contact = contact(&theirs).await?;
    sequences::enroll(&their_sequence, &[their_contact.id]).await?;
    let their_enrollment = enrollment(&their_contact).await?;
    let our_tag = tag(&ours).await?;
    let our_sequence = sequence(&ours, &our_tag, 1).await?;
    let url = format!("/{}/sequences", ours.slug);
    let theirs_here = format!("{url}/{}", their_sequence.id);

    for page in [theirs_here.clone(), format!("{theirs_here}/edit")] {
        app.get(page).acting_as(&user).await.assert_not_found();
    }
    app.delete(&theirs_here).acting_as(&user).await.assert_not_found();
    app.delete(format!("{theirs_here}/activation"))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.post(format!("{theirs_here}/enrollments"))
        .acting_as(&user)
        .await
        .assert_not_found();
    // Not through a sequence of our own either...
    app.delete(format!("{url}/{}/enrollments/{}", our_sequence.id, their_enrollment.id))
        .acting_as(&user)
        .await
        .assert_not_found();
    assert_eq!(enrollment(&their_contact).await?.status, EnrollmentStatus::Active);

    let their_step = &sequences::current_steps(&their_sequence).await?[0];
    let input = |rule: &Tag, id: Option<i64>| {
        json!({
            "name": "Welcome",
            "start_rules": any(vec![tag_rule(rule, IS)]),
            "stop_rules": any(vec![]),
            "steps": [{
                "id": id,
                "wait_amount": 1,
                "wait_unit": "days",
                "message_template_id": their_step.message_template_id,
                "body_params": ["x"],
            }],
        })
    };
    app.post(&url)
        .acting_as(&user)
        .json(input(&their_tag, None))
        .await
        .assert_invalid(&["start_rules.conditions.0.value", "steps.0.message_template_id"]);
    app.put(format!("{url}/{}", our_sequence.id))
        .acting_as(&user)
        .json(input(&our_tag, Some(their_step.id)))
        .await
        .assert_invalid(&["steps.0.message_template_id"]);

    Ok(())
}

#[laravel::test]
async fn lists_and_tags_of_a_sequence_cannot_be_deleted(app: Application) -> laravel::Result<()> {
    let company = company().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let tag = tag(&company).await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let mut sequence = sequence(&company, &tag, 1).await?;
    update!(sequence {
        stop_rules: any(vec![list_rule(&list, NEVER)])
    })
    .await?;

    app.delete(format!("/{}/tags/{}", company.slug, tag.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    app.delete(format!("/{}/contact-lists/{}", company.slug, list.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    app.assert_database_count("tags", 1).await;
    app.assert_database_count("contact_lists", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_deleted_sequence_does_not_send_what_was_queued(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = company().await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 1).await?;
    let contact = contact(&company).await?;
    sequences::enroll(&sequence, &[contact.id]).await?;
    app.travel(25.hours());
    run_sequences().await?;

    sequences::delete(sequence).await?;
    let message = Message::query().first_or_fail().await?;
    assert_eq!(
        (message.status, message.sequence_step_id),
        (MessageStatus::Failed, None)
    );

    Ok(())
}

#[laravel::test]
async fn results_count_how_far_each_message_got(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = company().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let tag = tag(&company).await?;
    let sequence = sequence(&company, &tag, 2).await?;
    let mut people = Contact::factory().count(4).recycle(&company).create().await?;
    update!(people[0] { name: "Asha Rao" }).await?;
    sequences::enroll(&sequence, &people.keys()).await?;
    app.travel(25.hours());
    run_sequences().await?;
    let statuses = [
        MessageStatus::Read,
        MessageStatus::Delivered,
        MessageStatus::Sent,
        MessageStatus::Failed,
    ];
    for (mut message, status) in Message::query()
        .order_by(Message::id)
        .get()
        .await?
        .into_iter()
        .zip(statuses)
    {
        update!(message { status }).await?;
    }
    change(&sequence, async |_| Ok(())).await?;
    run_sequences().await?;

    let steps = sequences::current_steps(&sequence).await?;
    app.get(format!(
        "/{}/sequences/{}?search=asha&status=active",
        company.slug, sequence.id
    ))
    .acting_as(&agent)
    .await
    .assert_inertia()
    .equals(
        &format!("results.{}", steps[0].id),
        json!({ "queued": 0, "sent": 3, "delivered": 2, "read": 1, "failed": 1 }),
    )
    .equals(&format!("waiting.{}", steps[1].id), 4)
    .has_count("enrollments.data", 1)
    .equals("enrollments.data.0.contact.name", "Asha Rao");

    Ok(())
}

#[laravel::test]
async fn whatsapp_events_start_and_stop_sequences(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = company().await?;
    let account = WhatsAppAccount::of(company.id).await?;
    Webhook::factory().recycle(&company).create().await?;
    let (read, replied) = (tag(&company).await?, contact(&company).await?);
    let mut sequence = sequence(&company, &read, 1).await?;
    update!(sequence { stop_on_reply: true }).await?;
    let campaign = create!(Campaign::factory() { read_tag_id: read.id })
        .recycle(&company)
        .await?;
    create!(Message {
        company: &company,
        contact: &replied,
        campaign: &campaign,
        direction: Direction::Outbound,
        body: "Hello",
        status: MessageStatus::Sent,
        wa_message_id: "wamid.out",
    })
    .await?;
    let deliver = async |mut value: serde_json::Value| {
        value["metadata"] = json!({ "phone_number_id": account.phone_number_id });
        let payload = json!({
            "entry": [{ "id": account.business_account_id, "changes": [{ "field": "messages", "value": value }] }]
        });
        webhooks::record(&account, serde_json::from_value(payload)?).await
    };

    app.travel(1.hour());
    deliver(json!({ "statuses": [{ "id": "wamid.out", "status": "read" }] })).await?;
    assert_eq!(enrollment(&replied).await?.status, EnrollmentStatus::Active);

    deliver(json!({
        "messages": [{ "id": "wamid.in", "from": replied.phone, "type": "text", "text": { "body": "Thanks" } }]
    }))
    .await?;
    assert_eq!(enrollment(&replied).await?.stop_reason, Some(StopReason::Replied));

    Ok(())
}

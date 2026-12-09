use chrono::{DateTime, Duration, TimeZone, Utc};
use chrono_tz::Tz;
use serenity::all::{ChannelId, GuildId, MessageId, UserId};
use sqlx::PgPool;

use super::events::{self, EventDetails, NewEvent};
use super::rsvps::{self, RsvpStatus};
use super::settings::{self, SettingsPatch};
use super::{DbError, Event, EventStatus, decode_snowflake, encode_snowflake};

const GUILD: GuildId = GuildId::new(1);

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2030, 1, 1, 12, 0, 0).unwrap()
}

fn details(starts_at: DateTime<Utc>, duration: Option<i32>) -> EventDetails {
    EventDetails {
        title: "Game night".into(),
        description: Some("Bring snacks".into()),
        location: Some("Lisbon".into()),
        starts_at,
        duration_minutes: duration,
    }
}

async fn make(
    pool: &PgPool,
    starts_at: DateTime<Utc>,
    duration: Option<i32>,
    reminder: Option<i32>,
) -> Event {
    let event = events::insert(
        pool,
        &NewEvent {
            guild_id: GUILD,
            channel_id: ChannelId::new(2),
            creator_id: UserId::new(3),
            details: details(starts_at, duration),
            tz: Tz::Europe__Lisbon,
            reminder_minutes: reminder,
        },
    )
    .await
    .unwrap();
    events::set_discord_ids(pool, event.id, MessageId::new(4), Some(ChannelId::new(5)))
        .await
        .unwrap();
    events::get(pool, GUILD, event.id).await.unwrap().unwrap()
}

#[test]
fn snowflake_bounds() {
    assert_eq!(encode_snowflake(5).unwrap(), 5);
    assert!(matches!(
        encode_snowflake(0),
        Err(DbError::InvalidSnowflake(0))
    ));
    assert!(encode_snowflake(u64::MAX).is_err());
    assert!(encode_snowflake(i64::MAX as u64 + 1).is_err());
    assert_eq!(decode_snowflake(7).unwrap(), 7);
    assert!(decode_snowflake(0).is_err());
    assert!(decode_snowflake(-1).is_err());
}

#[sqlx::test]
async fn settings_defaults_and_patch(pool: PgPool) {
    let s = settings::get_or_create(&pool, GUILD).await.unwrap();
    assert_eq!(s.default_tz, Tz::Europe__Lisbon);
    assert_eq!(s.default_reminder_minutes, Some(60));
    assert_eq!(s.events_channel_id, None);

    let s = settings::upsert(
        &pool,
        GUILD,
        &SettingsPatch {
            events_channel_id: Some(ChannelId::new(9)),
            default_tz: Some(Tz::America__New_York),
            default_reminder_minutes: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(s.events_channel_id, Some(ChannelId::new(9)));
    assert_eq!(s.default_tz, Tz::America__New_York);
    assert_eq!(s.default_reminder_minutes, Some(60));

    let s = settings::upsert(
        &pool,
        GUILD,
        &SettingsPatch {
            default_reminder_minutes: Some(None),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(s.default_reminder_minutes, None);
    assert_eq!(s.events_channel_id, Some(ChannelId::new(9)));

    let s = settings::get_or_create(&pool, GUILD).await.unwrap();
    assert_eq!(s.default_reminder_minutes, None);

    let fresh = settings::upsert(
        &pool,
        GuildId::new(2),
        &SettingsPatch {
            default_reminder_minutes: Some(Some(15)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(fresh.default_reminder_minutes, Some(15));
    assert_eq!(fresh.default_tz, Tz::Europe__Lisbon);
}

#[sqlx::test]
async fn insert_get_round_trip(pool: PgPool) {
    let inserted = events::insert(
        &pool,
        &NewEvent {
            guild_id: GUILD,
            channel_id: ChannelId::new(2),
            creator_id: UserId::new(3),
            details: details(t0(), Some(90)),
            tz: Tz::Europe__Lisbon,
            reminder_minutes: Some(30),
        },
    )
    .await
    .unwrap();
    assert_eq!(inserted.status, EventStatus::Scheduled);
    assert_eq!(inserted.message_id, None);
    assert_eq!(inserted.thread_id, None);
    assert_eq!(inserted.created_at, inserted.updated_at);
    assert!(inserted.created_at <= Utc::now());

    let got = events::get(&pool, GUILD, inserted.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got.guild_id, GUILD);
    assert_eq!(got.channel_id, ChannelId::new(2));
    assert_eq!(got.creator_id, UserId::new(3));
    assert_eq!(got.title, "Game night");
    assert_eq!(got.created_at, got.updated_at);
    assert!(got.created_at <= Utc::now());
    assert_eq!(got.description.as_deref(), Some("Bring snacks"));
    assert_eq!(got.location.as_deref(), Some("Lisbon"));
    assert_eq!(got.starts_at, t0());
    assert_eq!(got.duration_minutes, Some(90));
    assert_eq!(got.tz, Tz::Europe__Lisbon);
    assert_eq!(got.reminder_minutes, Some(30));
    assert_eq!(got.reminded_at, None);
    assert_eq!(got.archived_at, None);

    assert!(
        events::get(&pool, GuildId::new(99), got.id)
            .await
            .unwrap()
            .is_none()
    );
    events::delete(&pool, GuildId::new(99), got.id)
        .await
        .unwrap();
    assert!(events::get(&pool, GUILD, got.id).await.unwrap().is_some());
    events::delete(&pool, GUILD, got.id).await.unwrap();
    assert!(events::get(&pool, GUILD, got.id).await.unwrap().is_none());
}

#[sqlx::test]
async fn rsvp_upsert_and_cancelled(pool: PgPool) {
    let event = make(&pool, t0(), None, None).await;
    let user = UserId::new(10);
    let first = rsvps::upsert(&pool, GUILD, event.id, user, RsvpStatus::Going)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.status, RsvpStatus::Going);
    let second = rsvps::upsert(&pool, GUILD, event.id, user, RsvpStatus::Maybe)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(second.status, RsvpStatus::Maybe);
    assert!(second.updated_at >= first.updated_at);
    let list = rsvps::list(&pool, event.id).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].status, RsvpStatus::Maybe);

    events::cancel(&pool, GUILD, event.id)
        .await
        .unwrap()
        .unwrap();
    assert!(
        rsvps::upsert(&pool, GUILD, event.id, user, RsvpStatus::No)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        rsvps::upsert(&pool, GUILD, 9999, user, RsvpStatus::No)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test]
async fn rsvp_cannot_write_to_another_server(pool: PgPool) {
    let event = make(&pool, t0(), None, None).await;
    let user = UserId::new(10);

    let saved = rsvps::upsert(&pool, GuildId::new(99), event.id, user, RsvpStatus::Going)
        .await
        .unwrap();

    assert!(saved.is_none());
    assert!(rsvps::list(&pool, event.id).await.unwrap().is_empty());
}

#[sqlx::test]
async fn edit_clears_reminded_only_on_time_change(pool: PgPool) {
    let event = make(&pool, t0(), None, Some(60)).await;
    let claimed = events::claim_due_reminders(&pool, t0(), 10).await.unwrap();
    assert_eq!(claimed.len(), 1);

    let mut d = details(t0(), Some(30));
    d.title = "Renamed".into();
    let edited = events::edit(&pool, GUILD, event.id, &d)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(edited.title, "Renamed");
    assert!(edited.reminded_at.is_some());

    d.starts_at = t0() + Duration::hours(2);
    let edited = events::edit(&pool, GUILD, event.id, &d)
        .await
        .unwrap()
        .unwrap();
    assert!(edited.reminded_at.is_none());
    assert_eq!(edited.starts_at, d.starts_at);

    events::cancel(&pool, GUILD, event.id)
        .await
        .unwrap()
        .unwrap();
    assert!(
        events::edit(&pool, GUILD, event.id, &d)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        events::cancel(&pool, GUILD, event.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        events::edit(&pool, GUILD, 9999, &d)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test]
async fn reminders_claim_once_and_skip_late(pool: PgPool) {
    let event = make(&pool, t0(), None, Some(60)).await;
    let reminder_at = t0() - Duration::minutes(60);

    assert!(
        events::claim_due_reminders(&pool, reminder_at - Duration::minutes(1), 10)
            .await
            .unwrap()
            .is_empty()
    );
    let due = events::claim_due_reminders(&pool, reminder_at + Duration::minutes(10), 10)
        .await
        .unwrap();
    assert_eq!(due.len(), 1);
    assert!(!due[0].skip_late);
    assert!(due[0].event.reminded_at.is_some());
    assert!(
        events::claim_due_reminders(&pool, reminder_at + Duration::minutes(10), 10)
            .await
            .unwrap()
            .is_empty()
    );

    let late = make(&pool, t0(), None, Some(60)).await;
    let due = events::claim_due_reminders(&pool, reminder_at + Duration::minutes(61), 10)
        .await
        .unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].event.id, late.id);
    assert!(due[0].skip_late);
    assert_ne!(event.id, late.id);
}

#[sqlx::test]
async fn endings_respect_duration(pool: PgPool) {
    let with = make(&pool, t0(), Some(60), None).await;
    let without = make(&pool, t0(), None, None).await;

    let ended = events::claim_due_endings(&pool, t0() + Duration::minutes(30), 10)
        .await
        .unwrap();
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].id, without.id);
    assert_eq!(ended[0].status, EventStatus::Ended);

    let ended = events::claim_due_endings(&pool, t0() + Duration::minutes(60), 10)
        .await
        .unwrap();
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].id, with.id);
    assert!(
        events::claim_due_endings(&pool, t0() + Duration::hours(5), 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test]
async fn archives_skip_cancelled(pool: PgPool) {
    let keep = make(&pool, t0(), None, None).await;
    let cancelled = make(&pool, t0(), None, None).await;
    events::cancel(&pool, GUILD, cancelled.id)
        .await
        .unwrap()
        .unwrap();

    assert!(
        events::claim_due_archives(&pool, t0() + Duration::hours(23), 10)
            .await
            .unwrap()
            .is_empty()
    );
    let now = t0() + Duration::hours(24);
    let archived = events::claim_due_archives(&pool, now, 10).await.unwrap();
    assert_eq!(archived.len(), 1);
    assert_eq!(archived[0].id, keep.id);
    assert_eq!(archived[0].archived_at, Some(now));
    assert!(
        events::claim_due_archives(&pool, now, 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test]
async fn missing_threads_claim_and_set(pool: PgPool) {
    let event = events::insert(
        &pool,
        &NewEvent {
            guild_id: GUILD,
            channel_id: ChannelId::new(2),
            creator_id: UserId::new(3),
            details: details(t0(), None),
            tz: Tz::UTC,
            reminder_minutes: None,
        },
    )
    .await
    .unwrap();
    events::set_discord_ids(&pool, event.id, MessageId::new(4), None)
        .await
        .unwrap();

    assert_eq!(
        events::list_missing_threads(&pool, 10).await.unwrap(),
        [event.id]
    );
    let mut tx = pool.begin().await.unwrap();
    assert!(
        events::claim_missing_thread(&mut tx, event.id)
            .await
            .unwrap()
            .is_some()
    );
    let mut second_tx = pool.begin().await.unwrap();
    assert!(
        events::claim_missing_thread(&mut second_tx, event.id)
            .await
            .unwrap()
            .is_none()
    );
    second_tx.rollback().await.unwrap();
    events::record_thread_attempt(
        &mut tx,
        event.id,
        Some(MessageId::new(77)),
        Some(ChannelId::new(77)),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();

    assert!(
        events::list_missing_threads(&pool, 10)
            .await
            .unwrap()
            .is_empty()
    );
    let got = events::get(&pool, GUILD, event.id).await.unwrap().unwrap();
    assert_eq!(got.thread_id, Some(ChannelId::new(77)));
}

#[sqlx::test]
async fn list_upcoming_counts_going(pool: PgPool) {
    let now = t0();
    let soon = make(&pool, now + Duration::hours(1), None, None).await;
    let later = make(&pool, now + Duration::hours(2), None, None).await;
    let _past = make(&pool, now - Duration::hours(1), None, None).await;
    let running = make(&pool, now - Duration::minutes(10), Some(30), None).await;
    let cancelled = make(&pool, now + Duration::hours(3), None, None).await;
    events::cancel(&pool, GUILD, cancelled.id).await.unwrap();

    for (user, status) in [
        (1, RsvpStatus::Going),
        (2, RsvpStatus::Going),
        (3, RsvpStatus::Maybe),
    ] {
        rsvps::upsert(&pool, GUILD, soon.id, UserId::new(user), status)
            .await
            .unwrap();
    }

    let list = events::list_upcoming(&pool, GUILD, now, 10).await.unwrap();
    let ids: Vec<_> = list.iter().map(|u| u.event.id).collect();
    assert_eq!(ids, vec![running.id, soon.id, later.id]);
    assert_eq!(list[0].going_count, 0);
    assert_eq!(list[1].going_count, 2);
    assert_eq!(list[2].going_count, 0);

    let limited = events::list_upcoming(&pool, GUILD, now, 1).await.unwrap();
    assert_eq!(limited.len(), 1);
}

#[sqlx::test]
async fn failed_conversion_rolls_back_claims(pool: PgPool) {
    let event = make(&pool, t0(), Some(10), Some(30)).await;
    sqlx::query("UPDATE events SET thread_id = 9 WHERE id = $1")
        .bind(event.id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE events SET tz = 'Not/AZone' WHERE id = $1")
        .bind(event.id)
        .execute(&pool)
        .await
        .unwrap();
    let late = t0() + Duration::days(3);

    assert!(events::claim_due_reminders(&pool, late, 10).await.is_err());
    assert!(events::claim_due_endings(&pool, late, 10).await.is_err());
    assert!(events::claim_due_archives(&pool, late, 10).await.is_err());

    let (reminded, archived, status): (Option<DateTime<Utc>>, Option<DateTime<Utc>>, String) =
        sqlx::query_as("SELECT reminded_at, archived_at, status::text FROM events WHERE id = $1")
            .bind(event.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(reminded, None);
    assert_eq!(archived, None);
    assert_eq!(status, "scheduled");
}

use std::{sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use serenity::all::{
    AutoArchiveDuration, ChannelId, ChannelType, CreateAllowedMentions, CreateMessage,
    CreateThread, EditMessage, EditThread, Http, MessageId, UserId,
};
use sqlx::PgPool;

use crate::{
    Error,
    db::{
        Event, EventStatus,
        events::{self, DueReminder},
        rsvps::{self, Rsvp, RsvpStatus},
    },
    render,
};

pub const POLL_INTERVAL: Duration = Duration::from_secs(30);

const BATCH_LIMIT: i64 = 25;
const THREAD_TITLE_MAX: usize = 100;

#[serenity::async_trait]
pub trait DiscordActions: Send + Sync {
    /// Post a notice or reminder; allow mentions only for intended recipients.
    async fn post_in_thread(
        &self,
        thread_id: ChannelId,
        message: CreateMessage,
    ) -> Result<(), Error>;

    /// Refresh the event's embed and buttons in the original channel.
    async fn edit_event_message(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
        message: EditMessage,
    ) -> Result<(), Error>;

    /// Archive a thread without locking it.
    async fn archive_thread(&self, thread_id: ChannelId) -> Result<(), Error>;

    /// Create a public thread from the event message with a 7-day auto-archive.
    async fn create_thread(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
        title: &str,
    ) -> Result<ChannelId, Error>;

    /// Add a user to a thread. Used after a thread retry for the creator and
    /// for Going and Maybe users.
    async fn add_thread_member(&self, thread_id: ChannelId, user_id: UserId) -> Result<(), Error>;
}

#[serenity::async_trait]
impl DiscordActions for Http {
    async fn post_in_thread(
        &self,
        thread_id: ChannelId,
        message: CreateMessage,
    ) -> Result<(), Error> {
        thread_id.send_message(self, message).await?;
        Ok(())
    }

    async fn edit_event_message(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
        message: EditMessage,
    ) -> Result<(), Error> {
        channel_id.edit_message(self, message_id, message).await?;
        Ok(())
    }

    async fn archive_thread(&self, thread_id: ChannelId) -> Result<(), Error> {
        thread_id
            .edit_thread(self, EditThread::new().archived(true))
            .await?;
        Ok(())
    }

    async fn create_thread(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
        title: &str,
    ) -> Result<ChannelId, Error> {
        let title: String = title.chars().take(THREAD_TITLE_MAX).collect();
        let thread = channel_id
            .create_thread_from_message(
                self,
                message_id,
                CreateThread::new(title)
                    .kind(ChannelType::PublicThread)
                    .auto_archive_duration(AutoArchiveDuration::OneWeek),
            )
            .await?;
        Ok(thread.id)
    }

    async fn add_thread_member(&self, thread_id: ChannelId, user_id: UserId) -> Result<(), Error> {
        thread_id.add_thread_member(self, user_id).await?;
        Ok(())
    }
}

/// Poll every 30 seconds. Log job failures without stopping the poll loop.
pub async fn run<D: DiscordActions>(pool: PgPool, discord: Arc<D>) {
    let mut interval = tokio::time::interval(POLL_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        if let Err(error) = run_once(&pool, &*discord, Utc::now()).await {
            tracing::error!(?error, "scheduler tick failed");
        }
    }
}

/// Run one tick: retry missing threads, post due reminders unless late, end
/// due events, and archive due threads. Use the same now for the whole tick.
pub async fn run_once(
    pool: &PgPool,
    discord: &impl DiscordActions,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    let results = [
        ("thread retry", retry_threads(pool, discord).await),
        ("reminders", send_reminders(pool, discord, now).await),
        ("endings", end_events(pool, discord, now).await),
        ("archives", archive_threads(pool, discord, now).await),
    ];
    let mut first_error = None;
    for (job, result) in results {
        if let Err(error) = result {
            tracing::error!(job, ?error, "scheduler job failed");
            first_error.get_or_insert(error);
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn is_attending(rsvp: &Rsvp) -> bool {
    matches!(rsvp.status, RsvpStatus::Going | RsvpStatus::Maybe)
}

async fn retry_threads(pool: &PgPool, discord: &impl DiscordActions) -> Result<(), Error> {
    let mut tx = pool.begin().await?;
    let claimed = events::claim_missing_threads(&mut tx, BATCH_LIMIT).await?;
    for event in claimed {
        if let Err(error) = retry_thread(pool, &mut tx, discord, &event).await {
            tracing::warn!(event_id = event.id, ?error, "thread retry failed");
        }
    }
    tx.commit().await?;
    Ok(())
}

async fn retry_thread(
    pool: &PgPool,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    discord: &impl DiscordActions,
    event: &Event,
) -> Result<(), Error> {
    let Some(message_id) = event.message_id else {
        return Ok(());
    };
    let thread_id = discord
        .create_thread(event.channel_id, message_id, &event.title)
        .await?;
    events::set_thread_id(tx, event.id, thread_id).await?;

    let mut members = vec![event.creator_id];
    match rsvps::list(pool, event.id).await {
        Ok(list) => members.extend(list.iter().filter(|r| is_attending(r)).map(|r| r.user_id)),
        Err(error) => tracing::warn!(event_id = event.id, ?error, "listing RSVPs failed"),
    }
    let mut seen = std::collections::HashSet::new();
    members.retain(|user| seen.insert(*user));
    for user_id in members {
        if let Err(error) = discord.add_thread_member(thread_id, user_id).await {
            tracing::warn!(event_id = event.id, %user_id, ?error, "adding thread member failed");
        }
    }
    Ok(())
}

async fn send_reminders(
    pool: &PgPool,
    discord: &impl DiscordActions,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    let due = events::claim_due_reminders(pool, now, BATCH_LIMIT).await?;
    let mut first_error = None;
    for DueReminder { event, skip_late } in due {
        if skip_late {
            continue;
        }
        if let Err(error) = send_reminder(pool, discord, &event).await {
            tracing::warn!(event_id = event.id, ?error, "reminder failed");
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

async fn send_reminder(
    pool: &PgPool,
    discord: &impl DiscordActions,
    event: &Event,
) -> Result<(), Error> {
    let Some(thread_id) = event.thread_id else {
        return Ok(());
    };
    let users: Vec<UserId> = rsvps::list(pool, event.id)
        .await?
        .iter()
        .filter(|r| is_attending(r))
        .map(|r| r.user_id)
        .collect();
    let mentions: Vec<String> = users.iter().map(|u| format!("<@{u}>")).collect();
    let mut content = format!(
        "⏰ **{}** starts <t:{}:R>",
        event.title,
        event.starts_at.timestamp()
    );
    if !mentions.is_empty() {
        content.push('\n');
        content.push_str(&mentions.join(" "));
    }
    let message = CreateMessage::new()
        .content(content)
        .allowed_mentions(CreateAllowedMentions::new().users(users));
    discord.post_in_thread(thread_id, message).await
}

async fn end_events(
    pool: &PgPool,
    discord: &impl DiscordActions,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    let ended = events::claim_due_endings(pool, now, BATCH_LIMIT).await?;
    let mut first_error = None;
    for event in ended {
        if let Err(error) = end_event(pool, discord, &event).await {
            tracing::warn!(event_id = event.id, ?error, "ending update failed");
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

async fn end_event(
    pool: &PgPool,
    discord: &impl DiscordActions,
    event: &Event,
) -> Result<(), Error> {
    let Some(message_id) = event.message_id else {
        return Ok(());
    };
    let rsvps = rsvps::list(pool, event.id).await?;
    let message = EditMessage::new()
        .embed(render::event_embed(event, &rsvps))
        .components(render::event_buttons(event.id, EventStatus::Ended));
    discord
        .edit_event_message(event.channel_id, message_id, message)
        .await
}

async fn archive_threads(
    pool: &PgPool,
    discord: &impl DiscordActions,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    let due = events::claim_due_archives(pool, now, BATCH_LIMIT).await?;
    let mut first_error = None;
    for event in due {
        let Some(thread_id) = event.thread_id else {
            continue;
        };
        if let Err(error) = discord.archive_thread(thread_id).await {
            tracing::warn!(event_id = event.id, ?error, "archive failed");
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use chrono::{Duration as Dur, TimeZone};
    use chrono_tz::Tz;
    use serenity::all::GuildId;

    use super::*;
    use crate::db::events::{EventDetails, NewEvent};

    #[derive(Debug, PartialEq)]
    enum Call {
        Post(ChannelId),
        Edit(MessageId),
        Archive(ChannelId),
        Create(ChannelId),
        Member(ChannelId, UserId),
    }

    #[derive(Default)]
    struct Fake {
        calls: Mutex<Vec<Call>>,
        posts: Mutex<Vec<serenity::json::Value>>,
        fail_create: Mutex<Vec<MessageId>>,
    }

    impl Fake {
        fn calls(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|c| format!("{c:?}"))
                .collect()
        }
        fn count(&self, f: impl Fn(&Call) -> bool) -> usize {
            self.calls.lock().unwrap().iter().filter(|c| f(c)).count()
        }
    }

    #[serenity::async_trait]
    impl DiscordActions for Fake {
        async fn post_in_thread(&self, t: ChannelId, m: CreateMessage) -> Result<(), Error> {
            self.calls.lock().unwrap().push(Call::Post(t));
            self.posts
                .lock()
                .unwrap()
                .push(serenity::json::to_value(&m).unwrap());
            Ok(())
        }
        async fn edit_event_message(
            &self,
            _: ChannelId,
            m: MessageId,
            _: EditMessage,
        ) -> Result<(), Error> {
            self.calls.lock().unwrap().push(Call::Edit(m));
            Ok(())
        }
        async fn archive_thread(&self, t: ChannelId) -> Result<(), Error> {
            self.calls.lock().unwrap().push(Call::Archive(t));
            Ok(())
        }
        async fn create_thread(
            &self,
            c: ChannelId,
            m: MessageId,
            _: &str,
        ) -> Result<ChannelId, Error> {
            self.calls.lock().unwrap().push(Call::Create(c));
            if self.fail_create.lock().unwrap().contains(&m) {
                anyhow::bail!("create failed");
            }
            Ok(ChannelId::new(900 + m.get()))
        }
        async fn add_thread_member(&self, t: ChannelId, u: UserId) -> Result<(), Error> {
            self.calls.lock().unwrap().push(Call::Member(t, u));
            Ok(())
        }
    }

    const GUILD: GuildId = GuildId::new(1);

    fn t0() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2030, 1, 1, 12, 0, 0).unwrap()
    }

    async fn make(
        pool: &PgPool,
        starts_at: DateTime<Utc>,
        msg: u64,
        thread: Option<u64>,
        reminder: Option<i32>,
    ) -> Event {
        let event = events::insert(
            pool,
            &NewEvent {
                guild_id: GUILD,
                channel_id: ChannelId::new(2),
                creator_id: UserId::new(3),
                details: EventDetails {
                    title: "Game night".into(),
                    description: None,
                    location: None,
                    starts_at,
                    duration_minutes: Some(60),
                },
                tz: Tz::Europe__Lisbon,
                reminder_minutes: reminder,
            },
        )
        .await
        .unwrap();
        events::set_discord_ids(
            pool,
            event.id,
            MessageId::new(msg),
            thread.map(ChannelId::new),
        )
        .await
        .unwrap();
        events::get(pool, GUILD, event.id).await.unwrap().unwrap()
    }

    #[sqlx::test]
    async fn reminder_posts_once_with_exact_mentions(pool: PgPool) {
        let e = make(&pool, t0(), 4, Some(5), Some(30)).await;
        rsvps::upsert(&pool, e.id, UserId::new(10), RsvpStatus::Going)
            .await
            .unwrap();
        rsvps::upsert(&pool, e.id, UserId::new(11), RsvpStatus::Maybe)
            .await
            .unwrap();
        rsvps::upsert(&pool, e.id, UserId::new(12), RsvpStatus::No)
            .await
            .unwrap();
        let fake = Fake::default();
        let now = t0() - Dur::minutes(25);
        run_once(&pool, &fake, now).await.unwrap();
        run_once(&pool, &fake, now + Dur::minutes(1)).await.unwrap();
        assert_eq!(fake.count(|c| matches!(c, Call::Post(_))), 1);
        let post = fake.posts.lock().unwrap()[0].to_string();
        assert!(post.contains("<@10>") && post.contains("<@11>"));
        assert!(!post.contains("<@12>"));
        assert!(post.contains(&format!("<t:{}:R>", t0().timestamp())));
        assert!(post.contains("Game night"));
    }

    #[sqlx::test]
    async fn late_reminder_is_skipped(pool: PgPool) {
        make(&pool, t0(), 4, Some(5), Some(30)).await;
        let fake = Fake::default();
        run_once(&pool, &fake, t0() - Dur::minutes(30) + Dur::hours(2))
            .await
            .unwrap();
        assert_eq!(fake.count(|c| matches!(c, Call::Post(_))), 0);
    }

    #[sqlx::test]
    async fn ended_edits_message_once(pool: PgPool) {
        make(&pool, t0(), 4, Some(5), None).await;
        let fake = Fake::default();
        let now = t0() + Dur::minutes(61);
        run_once(&pool, &fake, now).await.unwrap();
        run_once(&pool, &fake, now + Dur::minutes(1)).await.unwrap();
        assert_eq!(fake.count(|c| matches!(c, Call::Edit(_))), 1);
    }

    #[sqlx::test]
    async fn archive_once_and_never_for_cancelled(pool: PgPool) {
        make(&pool, t0(), 4, Some(5), None).await;
        let cancelled = make(&pool, t0(), 6, Some(7), None).await;
        events::cancel(&pool, GUILD, cancelled.id).await.unwrap();
        let fake = Fake::default();
        let now = t0() + Dur::hours(25);
        run_once(&pool, &fake, now).await.unwrap();
        run_once(&pool, &fake, now + Dur::minutes(1)).await.unwrap();
        assert_eq!(fake.count(|c| matches!(c, Call::Archive(_))), 1);
        assert_eq!(fake.count(|c| *c == Call::Archive(ChannelId::new(7))), 0);
    }

    #[sqlx::test]
    async fn thread_retry_creates_and_adds_members(pool: PgPool) {
        let e = make(&pool, t0(), 4, None, None).await;
        rsvps::upsert(&pool, e.id, UserId::new(10), RsvpStatus::Going)
            .await
            .unwrap();
        rsvps::upsert(&pool, e.id, UserId::new(11), RsvpStatus::Maybe)
            .await
            .unwrap();
        rsvps::upsert(&pool, e.id, UserId::new(12), RsvpStatus::No)
            .await
            .unwrap();
        let fake = Fake::default();
        run_once(&pool, &fake, t0() - Dur::hours(1)).await.unwrap();
        let got = events::get(&pool, GUILD, e.id).await.unwrap().unwrap();
        assert_eq!(got.thread_id, Some(ChannelId::new(904)));
        let t = ChannelId::new(904);
        for u in [3, 10, 11] {
            assert_eq!(fake.count(|c| *c == Call::Member(t, UserId::new(u))), 1);
        }
        assert_eq!(fake.count(|c| *c == Call::Member(t, UserId::new(12))), 0);
    }

    #[sqlx::test]
    async fn failing_create_thread_does_not_block_others(pool: PgPool) {
        let bad = make(&pool, t0(), 4, None, None).await;
        let good = make(&pool, t0() + Dur::minutes(1), 6, None, None).await;
        make(&pool, t0(), 8, Some(9), None).await;
        let fake = Fake::default();
        fake.fail_create.lock().unwrap().push(MessageId::new(4));
        let now = t0() + Dur::minutes(61);
        run_once(&pool, &fake, now).await.unwrap();
        let bad = events::get(&pool, GUILD, bad.id).await.unwrap().unwrap();
        let good = events::get(&pool, GUILD, good.id).await.unwrap().unwrap();
        assert_eq!(bad.thread_id, None);
        assert!(good.thread_id.is_some());
        assert!(
            fake.count(|c| matches!(c, Call::Edit(_))) >= 1,
            "{:?}",
            fake.calls()
        );
    }
}

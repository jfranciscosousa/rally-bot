use std::{sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use serenity::all::{
    AutoArchiveDuration, ChannelId, ChannelType, CreateAllowedMentions, CreateMessage,
    CreateThread, EditMessage, EditThread, Http, HttpError, MessageId, Nonce, UserId,
};
use sqlx::PgPool;

use crate::{
    Error,
    db::{
        Event, EventId,
        events::{self, DueReminder},
        rsvps::{self, Rsvp, RsvpStatus},
    },
    render,
};

pub const POLL_INTERVAL: Duration = Duration::from_secs(30);

const BATCH_LIMIT: i64 = 25;
const THREAD_TITLE_MAX: usize = 100;
const MAX_MENTIONS_PER_MESSAGE: usize = 90;
const MAX_CONTENT_CHARS: usize = 1900;
/// Discord JSON error code: a thread already exists for this message.
const THREAD_ALREADY_CREATED_CODE: isize = 160004;

/// True when Discord reports that the message already has a thread. Keep the
/// serenity error inside the `anyhow` error so the downcast works.
fn is_thread_already_created(error: &Error) -> bool {
    matches!(
        error.downcast_ref::<serenity::Error>(),
        Some(serenity::Error::Http(HttpError::UnsuccessfulRequest(response)))
            if response.error.code == THREAD_ALREADY_CREATED_CODE
    )
}

#[serenity::async_trait]
pub trait DiscordActions: Send + Sync {
    async fn post_message(
        &self,
        channel_id: ChannelId,
        message: CreateMessage,
    ) -> Result<MessageId, Error>;

    /// Refresh the event post or the controls in its thread.
    async fn edit_event_message(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
        message: EditMessage,
    ) -> Result<(), Error>;

    /// Archive a thread without locking it.
    async fn archive_thread(&self, thread_id: ChannelId) -> Result<(), Error>;

    /// Create a public thread from the starter message with a 7-day auto-archive.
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
    async fn post_message(
        &self,
        channel_id: ChannelId,
        message: CreateMessage,
    ) -> Result<MessageId, Error> {
        Ok(channel_id.send_message(self, message).await?.id)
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

/// Run the scheduled jobs with the same timestamp for the whole tick.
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
        (
            "thread event posts",
            backfill_thread_events(pool, discord, now).await,
        ),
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

async fn backfill_thread_events(
    pool: &PgPool,
    discord: &impl DiscordActions,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    let mut first_error = None;
    for id in events::list_missing_thread_controls(pool, now, BATCH_LIMIT).await? {
        if let Err(error) = post_thread_event(pool, discord, id).await {
            tracing::warn!(
                event_id = id,
                ?error,
                "Could not post the event in its thread"
            );
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

pub async fn post_thread_event(
    pool: &PgPool,
    discord: &impl DiscordActions,
    event_id: EventId,
) -> Result<(), Error> {
    let mut tx = pool.begin().await?;
    let Some(event) = events::claim_thread_event_post(&mut tx, event_id).await? else {
        return Ok(());
    };
    let Some(thread_id) = event.thread_id else {
        return Ok(());
    };
    let rsvps = rsvps::list(&mut *tx, event_id).await?;
    let message = render::event_post(&event, &rsvps)
        .nonce(Nonce::String(format!("rsvp:{event_id}")))
        .enforce_nonce(true);
    // Bound the time we hold the event lock across the Discord request.
    let sent = tokio::time::timeout(
        Duration::from_secs(5),
        discord.post_message(thread_id, message),
    )
    .await
    .map_err(Error::from)
    .and_then(|result| result);
    events::record_thread_controls_attempt(&mut tx, event_id, sent.as_ref().ok().copied()).await?;
    tx.commit().await?;
    sent.map(|_| ())
}

fn is_attending(rsvp: &Rsvp) -> bool {
    matches!(rsvp.status, RsvpStatus::Going | RsvpStatus::Maybe)
}

async fn retry_threads(pool: &PgPool, discord: &impl DiscordActions) -> Result<(), Error> {
    let mut first_error = None;
    for id in events::list_missing_threads(pool, BATCH_LIMIT).await? {
        if let Err(error) = setup_thread(pool, discord, id).await {
            tracing::warn!(event_id = id, ?error, "Could not set up the event thread");
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

pub async fn setup_thread(
    pool: &PgPool,
    discord: &impl DiscordActions,
    event_id: EventId,
) -> Result<(), Error> {
    let mut tx = pool.begin().await?;
    let Some(setup) = events::claim_missing_thread(&mut tx, event_id).await? else {
        return Ok(());
    };

    let mut starter_id = setup.starter_id;
    // Bound the row lock while we post the starter and create its thread.
    let created = tokio::time::timeout(Duration::from_secs(5), async {
        let message_id = match starter_id {
            Some(id) => id,
            None => {
                let message = CreateMessage::new()
                    .content(format!("Thread about event {}", setup.title))
                    .allowed_mentions(CreateAllowedMentions::new())
                    .nonce(Nonce::String(format!("topic:{event_id}")))
                    .enforce_nonce(true);
                let id = discord.post_message(setup.channel_id, message).await?;
                starter_id = Some(id);
                id
            }
        };
        match discord
            .create_thread(setup.channel_id, message_id, &setup.title)
            .await
        {
            // Discord uses the starter message ID as the thread ID.
            Err(error) if is_thread_already_created(&error) => Ok(ChannelId::new(message_id.get())),
            result => result,
        }
    })
    .await
    .map_err(Error::from)
    .and_then(|result| result);

    // Keep the starter even if thread creation fails, so the retry uses the same post.
    events::record_thread_attempt(
        &mut tx,
        event_id,
        starter_id,
        created.as_ref().ok().copied(),
    )
    .await?;
    tx.commit().await?;
    let thread_id = created?;

    let mut members = vec![setup.creator_id];
    match rsvps::list(pool, event_id).await {
        Ok(list) => members.extend(list.iter().filter(|r| is_attending(r)).map(|r| r.user_id)),
        Err(error) => tracing::warn!(event_id, ?error, "Could not list RSVPs"),
    }
    let mut seen = std::collections::HashSet::new();
    members.retain(|user| seen.insert(*user));
    for user_id in members {
        if let Err(error) = discord.add_thread_member(thread_id, user_id).await {
            tracing::warn!(event_id, %user_id, ?error, "Could not add the user to the thread");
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
    let header = format!(
        "\u{23f0} **{}** starts <t:{}:R>",
        event.title,
        event.starts_at.timestamp()
    );
    for (content, users) in split_reminder(&header, &users) {
        let message = CreateMessage::new()
            .content(content)
            .allowed_mentions(CreateAllowedMentions::new().users(users));
        discord.post_message(thread_id, message).await?;
    }
    Ok(())
}

/// Split a reminder into messages. The first message has the header. Each
/// message has at most 90 mentions and fewer than 1,900 characters, and lists
/// exactly the users it mentions.
fn split_reminder(header: &str, users: &[UserId]) -> Vec<(String, Vec<UserId>)> {
    let mut messages = Vec::new();
    let mut content = header.to_owned();
    let mut batch: Vec<UserId> = Vec::new();
    for user in users {
        let mention = format!("<@{user}>");
        let separator = if batch.is_empty() { "\n" } else { " " };
        if batch.len() >= MAX_MENTIONS_PER_MESSAGE
            || content.len() + separator.len() + mention.len() > MAX_CONTENT_CHARS
        {
            messages.push((std::mem::take(&mut content), std::mem::take(&mut batch)));
            content.push_str(&mention);
        } else {
            content.push_str(separator);
            content.push_str(&mention);
        }
        batch.push(*user);
    }
    messages.push((content, batch));
    messages
}

async fn end_events(
    pool: &PgPool,
    discord: &impl DiscordActions,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    let ended = events::claim_due_endings(pool, now, BATCH_LIMIT).await?;
    let mut first_error = None;
    for event in ended {
        if let Err(error) = refresh_event_posts(pool, discord, event.id).await {
            tracing::warn!(event_id = event.id, ?error, "ending update failed");
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

pub async fn refresh_event_posts(
    pool: &PgPool,
    discord: &impl DiscordActions,
    event_id: EventId,
) -> Result<(), Error> {
    // Serialize updates so both posts receive the latest RSVP counts and event status.
    let mut tx = pool.begin().await?;
    let Some(event) = events::lock_event_posts(&mut tx, event_id).await? else {
        return Ok(());
    };
    let Some(message_id) = event.message_id else {
        return Ok(());
    };
    let rsvps = rsvps::list(&mut *tx, event_id).await?;
    let message = EditMessage::new()
        .embed(render::event_embed(&event, &rsvps))
        .components(render::event_buttons(event.id, event.status));
    tokio::time::timeout(Duration::from_secs(5), async {
        let parent = discord.edit_event_message(event.channel_id, message_id, message.clone());
        let thread = async {
            if let Some((thread_id, message_id)) =
                event.thread_id.zip(event.thread_controls_message_id)
            {
                // Clear the label on older posts that had buttons but no embed.
                discord
                    .edit_event_message(thread_id, message_id, message.content(""))
                    .await?;
            }
            Ok(())
        };
        let (parent, thread) = tokio::join!(parent, thread);
        parent.and(thread)
    })
    .await??;
    tx.commit().await?;
    Ok(())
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
    use crate::db::{
        EventStatus,
        events::{EventDetails, NewEvent},
    };

    #[derive(Debug, PartialEq)]
    enum Call {
        Post(ChannelId),
        Controls(ChannelId),
        Edit(MessageId),
        Archive(ChannelId),
        Starter(ChannelId),
        Create(ChannelId, MessageId),
        Member(ChannelId, UserId),
    }

    #[derive(Default)]
    struct Fake {
        calls: Mutex<Vec<Call>>,
        posts: Mutex<Vec<serenity::json::Value>>,
        starters: Mutex<Vec<serenity::json::Value>>,
        controls: Mutex<Vec<serenity::json::Value>>,
        edits: Mutex<Vec<(ChannelId, MessageId, serenity::json::Value)>>,
        fail_create: Mutex<Vec<MessageId>>,
        fail_controls: Mutex<Vec<ChannelId>>,
        already_created: Mutex<Vec<MessageId>>,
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
        async fn post_message(&self, t: ChannelId, m: CreateMessage) -> Result<MessageId, Error> {
            let post = serenity::json::to_value(&m).unwrap();
            if let Some(id) = post["nonce"]
                .as_str()
                .and_then(|nonce| nonce.strip_prefix("topic:"))
                .map(|id| id.parse().unwrap())
            {
                self.calls.lock().unwrap().push(Call::Starter(t));
                self.starters.lock().unwrap().push(post);
                return Ok(starter_id(id));
            }
            if post["enforce_nonce"] == true {
                self.calls.lock().unwrap().push(Call::Controls(t));
                if self.fail_controls.lock().unwrap().contains(&t) {
                    anyhow::bail!("controls failed");
                }
                self.controls.lock().unwrap().push(post);
            } else {
                self.calls.lock().unwrap().push(Call::Post(t));
                self.posts.lock().unwrap().push(post);
            }
            Ok(MessageId::new(1_000 + t.get()))
        }
        async fn edit_event_message(
            &self,
            channel: ChannelId,
            m: MessageId,
            edit: EditMessage,
        ) -> Result<(), Error> {
            self.calls.lock().unwrap().push(Call::Edit(m));
            self.edits
                .lock()
                .unwrap()
                .push((channel, m, serenity::json::to_value(&edit).unwrap()));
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
            self.calls.lock().unwrap().push(Call::Create(c, m));
            if self.fail_create.lock().unwrap().contains(&m) {
                anyhow::bail!("create failed");
            }
            if self.already_created.lock().unwrap().contains(&m) {
                return Err(already_created_error().await);
            }
            Ok(ChannelId::new(m.get()))
        }
        async fn add_thread_member(&self, t: ChannelId, u: UserId) -> Result<(), Error> {
            self.calls.lock().unwrap().push(Call::Member(t, u));
            Ok(())
        }
    }

    /// Build the real serenity error that Discord code 160004 produces.
    async fn already_created_error() -> Error {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let body = r#"{"code": 160004, "message": "A thread has already been created for this message"}"#;
            let response = format!(
                "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        });
        let http = serenity::http::HttpBuilder::new("token")
            .proxy(format!("http://{addr}"))
            .ratelimiter_disabled(true)
            .build();
        DiscordActions::create_thread(&http, ChannelId::new(2), MessageId::new(4), "t")
            .await
            .unwrap_err()
    }

    const GUILD: GuildId = GuildId::new(1);

    fn starter_id(event_id: EventId) -> MessageId {
        MessageId::new(900 + u64::try_from(event_id).unwrap())
    }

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
        rsvps::upsert(&pool, e.guild_id, e.id, UserId::new(10), RsvpStatus::Going)
            .await
            .unwrap();
        rsvps::upsert(&pool, e.guild_id, e.id, UserId::new(11), RsvpStatus::Maybe)
            .await
            .unwrap();
        rsvps::upsert(&pool, e.guild_id, e.id, UserId::new(12), RsvpStatus::No)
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
        assert_allowed_users(&fake.posts.lock().unwrap()[0], &[10, 11]);
    }

    fn assert_allowed_users(post: &serenity::json::Value, expected: &[u64]) {
        let allowed = &post["allowed_mentions"];
        let mut users: Vec<u64> = allowed["users"]
            .as_array()
            .expect("users list")
            .iter()
            .map(|u| u.as_str().unwrap().parse().unwrap())
            .collect();
        users.sort_unstable();
        assert_eq!(users, expected);
        let parse = allowed["parse"].as_array().cloned().unwrap_or_default();
        assert!(parse.is_empty(), "{parse:?}");
        assert!(allowed["roles"].as_array().is_none_or(|r| r.is_empty()));
    }

    #[sqlx::test]
    async fn large_reminder_is_split(pool: PgPool) {
        let e = make(&pool, t0(), 4, Some(5), Some(30)).await;
        for u in 100..350u64 {
            rsvps::upsert(&pool, e.guild_id, e.id, UserId::new(u), RsvpStatus::Going)
                .await
                .unwrap();
        }
        let fake = Fake::default();
        run_once(&pool, &fake, t0() - Dur::minutes(25))
            .await
            .unwrap();
        let posts = fake.posts.lock().unwrap();
        assert!(posts.len() >= 3);
        assert!(posts[0]["content"].as_str().unwrap().contains("Game night"));
        let mut all = Vec::new();
        for post in posts.iter() {
            let content = post["content"].as_str().unwrap();
            assert!(content.len() < MAX_CONTENT_CHARS);
            let users: Vec<u64> = post["allowed_mentions"]["users"]
                .as_array()
                .unwrap()
                .iter()
                .map(|u| u.as_str().unwrap().parse().unwrap())
                .collect();
            assert!(users.len() <= MAX_MENTIONS_PER_MESSAGE);
            assert_eq!(content.matches("<@").count(), users.len());
            for u in &users {
                assert!(content.contains(&format!("<@{u}>")));
            }
            all.extend(users);
        }
        all.sort_unstable();
        assert_eq!(all, (100..350u64).collect::<Vec<_>>());
    }

    #[sqlx::test]
    async fn posts_full_event_in_thread_once_and_disables_rsvps_on_end(pool: PgPool) {
        let event = make(&pool, t0(), 4, Some(5), None).await;
        let fake = Fake::default();
        let thread = ChannelId::new(5);
        let controls_message = MessageId::new(1_005);

        rsvps::upsert(&pool, GUILD, event.id, event.creator_id, RsvpStatus::Going)
            .await
            .unwrap();
        let attendees = rsvps::list(&pool, event.id).await.unwrap();
        let original = serenity::json::to_value(render::event_post(&event, &attendees)).unwrap();

        for now in [t0() - Dur::hours(1), t0(), t0() + Dur::hours(1)] {
            run_once(&pool, &fake, now).await.unwrap();
        }

        let event = events::get(&pool, GUILD, event.id).await.unwrap().unwrap();
        assert_eq!(event.thread_controls_message_id, Some(controls_message));
        assert_eq!(fake.count(|call| *call == Call::Controls(thread)), 1);
        assert!(fake.starters.lock().unwrap().is_empty());
        let controls = fake.controls.lock().unwrap();
        assert_eq!(controls[0]["embeds"], original["embeds"]);
        assert_eq!(controls[0]["components"], original["components"]);
        assert!(controls[0]["content"].is_null());

        let edits = fake.edits.lock().unwrap();
        assert_eq!(edits.len(), 2);
        let (_, _, parent) = edits
            .iter()
            .find(|(channel, id, _)| (*channel, *id) == (event.channel_id, MessageId::new(4)))
            .unwrap();
        let (_, _, edit) = edits
            .iter()
            .find(|(channel, id, _)| (*channel, *id) == (thread, controls_message))
            .unwrap();
        assert_eq!(edit["embeds"], parent["embeds"]);
        assert_eq!(edit["embeds"][0]["footer"]["text"], "Ended");
        assert_eq!(edit["components"], parent["components"]);
        assert_eq!(
            edit["components"],
            serenity::json::to_value(render::event_buttons(event.id, EventStatus::Ended)).unwrap()
        );
    }

    #[sqlx::test]
    async fn refresh_updates_both_copies_after_an_rsvp_and_edit(pool: PgPool) {
        let event = make(&pool, t0(), 4, Some(5), None).await;
        let fake = Fake::default();
        post_thread_event(&pool, &fake, event.id).await.unwrap();
        rsvps::upsert(&pool, GUILD, event.id, UserId::new(42), RsvpStatus::Maybe)
            .await
            .unwrap();
        events::edit(
            &pool,
            GUILD,
            event.id,
            &EventDetails {
                title: "Board games".into(),
                description: None,
                location: None,
                starts_at: t0(),
                duration_minutes: None,
            },
        )
        .await
        .unwrap();
        refresh_event_posts(&pool, &fake, event.id).await.unwrap();

        let edits = fake.edits.lock().unwrap();
        assert_eq!(edits.len(), 2);
        for (_, _, edit) in edits.iter() {
            assert_eq!(edit["embeds"][0]["title"], "Board games");
            assert!(
                edit["embeds"][0]["fields"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|field| { field["name"] == "❓ Maybe (1)" && field["value"] == "<@42>" })
            );
        }
        assert_eq!(edits[0].2["components"], edits[1].2["components"]);
    }

    #[sqlx::test]
    async fn retries_a_failed_controls_post_without_blocking_others(pool: PgPool) {
        let first = make(&pool, t0(), 4, Some(5), None).await;
        let second = make(&pool, t0(), 6, Some(7), None).await;
        let fake = Fake::default();
        fake.fail_controls.lock().unwrap().push(ChannelId::new(5));
        let now = t0() - Dur::hours(1);

        assert!(run_once(&pool, &fake, now).await.is_err());
        let first = events::get(&pool, GUILD, first.id).await.unwrap().unwrap();
        let second = events::get(&pool, GUILD, second.id).await.unwrap().unwrap();
        assert_eq!(first.thread_controls_message_id, None);
        assert!(second.thread_controls_message_id.is_some());

        fake.fail_controls.lock().unwrap().clear();
        run_once(&pool, &fake, now).await.unwrap();
        assert_eq!(
            fake.count(|call| *call == Call::Controls(ChannelId::new(5))),
            2
        );
        assert_eq!(
            fake.count(|call| *call == Call::Controls(ChannelId::new(7))),
            1
        );
    }

    #[sqlx::test]
    async fn thread_retry_reuses_starter_after_create_failure(pool: PgPool) {
        let event = make(&pool, t0(), 4, None, None).await;
        let fake = Fake::default();
        let starter = starter_id(event.id);
        let thread = ChannelId::new(starter.get());
        fake.fail_create.lock().unwrap().push(starter);

        assert!(setup_thread(&pool, &fake, event.id).await.is_err());
        fake.fail_create.lock().unwrap().clear();
        fake.already_created.lock().unwrap().push(starter);
        run_once(&pool, &fake, t0() - Dur::hours(1)).await.unwrap();

        let got = events::get(&pool, GUILD, event.id).await.unwrap().unwrap();
        assert_eq!(got.thread_id, Some(thread));
        assert_eq!(fake.count(|c| *c == Call::Starter(event.channel_id)), 1);
        assert_eq!(
            fake.count(|c| *c == Call::Create(event.channel_id, starter)),
            2
        );
        assert_eq!(
            fake.count(|c| *c == Call::Member(thread, UserId::new(3))),
            1
        );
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
        rsvps::upsert(&pool, e.guild_id, e.id, UserId::new(10), RsvpStatus::Going)
            .await
            .unwrap();
        rsvps::upsert(&pool, e.guild_id, e.id, UserId::new(11), RsvpStatus::Maybe)
            .await
            .unwrap();
        rsvps::upsert(&pool, e.guild_id, e.id, UserId::new(12), RsvpStatus::No)
            .await
            .unwrap();
        let fake = Fake::default();
        run_once(&pool, &fake, t0() - Dur::hours(1)).await.unwrap();
        let got = events::get(&pool, GUILD, e.id).await.unwrap().unwrap();
        let starter = starter_id(e.id);
        let t = ChannelId::new(starter.get());
        assert_eq!(got.thread_id, Some(t));
        assert_eq!(got.message_id, Some(MessageId::new(4)));
        assert_eq!(fake.count(|c| *c == Call::Create(e.channel_id, starter)), 1);
        let starters = fake.starters.lock().unwrap();
        assert_eq!(starters[0]["content"], "Thread about event Game night");
        assert_eq!(starters[0]["components"], serenity::json::Value::Null);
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
        fake.fail_create.lock().unwrap().push(starter_id(bad.id));
        let now = t0() + Dur::minutes(61);
        assert!(run_once(&pool, &fake, now).await.is_err());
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

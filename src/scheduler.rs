#![allow(dead_code, unused_variables)] // S7 removes these allowances when it implements jobs.

use std::{sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use serenity::all::{ChannelId, CreateMessage, EditMessage, Http, MessageId, UserId};
use sqlx::PgPool;

use crate::Error;

pub const POLL_INTERVAL: Duration = Duration::from_secs(30);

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
        todo!()
    }

    async fn edit_event_message(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
        message: EditMessage,
    ) -> Result<(), Error> {
        todo!()
    }

    async fn archive_thread(&self, thread_id: ChannelId) -> Result<(), Error> {
        todo!()
    }

    async fn create_thread(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
        title: &str,
    ) -> Result<ChannelId, Error> {
        todo!()
    }

    async fn add_thread_member(&self, thread_id: ChannelId, user_id: UserId) -> Result<(), Error> {
        todo!()
    }
}

/// Poll every 30 seconds. Log job failures without stopping the poll loop.
pub async fn run<D: DiscordActions>(pool: PgPool, discord: Arc<D>) {
    todo!()
}

/// Run one tick: retry missing threads, post due reminders unless late, end
/// due events, and archive due threads. Use the same now for the whole tick.
pub async fn run_once(
    pool: &PgPool,
    discord: &impl DiscordActions,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    todo!()
}

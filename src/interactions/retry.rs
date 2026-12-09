#![allow(dead_code, unused_variables)] // S6 removes these allowances when it implements retries.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use serenity::all::{ComponentInteraction, Context, InteractionId, UserId};

use crate::{
    Data, Error,
    commands::event::{CreateOptions, EventModal},
};

pub const RETRY_TTL: Duration = Duration::from_secs(15 * 60);

pub struct RetryDraft {
    pub source_id: InteractionId,
    pub options: CreateOptions,
    pub input: EventModal,
    pub expires_at: Instant,
}

#[derive(Default)]
pub struct RetryCache {
    drafts: Mutex<HashMap<UserId, RetryDraft>>,
}

impl RetryCache {
    /// Store the user's latest draft for 15 minutes. Use the invalid modal
    /// submission's ID as the token in the button ID.
    pub fn remember(
        &self,
        user: UserId,
        source_id: InteractionId,
        options: CreateOptions,
        input: EventModal,
    ) -> Result<(), Error> {
        todo!()
    }

    /// Take the draft only if it belongs to the user, matches this button's
    /// token, and has not expired.
    pub fn take(
        &self,
        user: UserId,
        source_id: InteractionId,
    ) -> Result<Option<RetryDraft>, Error> {
        todo!()
    }
}

/// Reopen the event form with the cached input. If the draft is missing or
/// expired, tell the user to run /event again.
pub async fn handle(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    source_id: InteractionId,
) -> Result<(), Error> {
    todo!()
}

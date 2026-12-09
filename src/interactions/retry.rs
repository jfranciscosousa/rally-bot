use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use anyhow::anyhow;
use serenity::all::{
    ComponentInteraction, Context, CreateInteractionResponse, CreateInteractionResponseMessage,
    InteractionId, UserId,
};

use crate::{
    Data, Error,
    commands::event::{CreateOptions, EventModal, open_event_modal, submit_create},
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
        let mut drafts = self
            .drafts
            .lock()
            .map_err(|_| anyhow!("Retry cache lock is poisoned"))?;
        let now = Instant::now();
        drafts.retain(|_, draft| draft.expires_at > now);
        drafts.insert(
            user,
            RetryDraft {
                source_id,
                options,
                input,
                expires_at: now + RETRY_TTL,
            },
        );
        Ok(())
    }

    /// Take the draft only if it belongs to the user, matches this button's
    /// token, and has not expired.
    pub fn take(
        &self,
        user: UserId,
        source_id: InteractionId,
    ) -> Result<Option<RetryDraft>, Error> {
        let mut drafts = self
            .drafts
            .lock()
            .map_err(|_| anyhow!("Retry cache lock is poisoned"))?;
        if drafts
            .get(&user)
            .is_some_and(|draft| draft.source_id == source_id && draft.expires_at > Instant::now())
        {
            Ok(drafts.remove(&user))
        } else {
            Ok(None)
        }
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
    let user = interaction.user.id;
    let Some(draft) = data.retry_cache.take(user, source_id)? else {
        interaction
            .create_response(
                ctx,
                CreateInteractionResponse::Message(
                    CreateInteractionResponseMessage::new()
                        .content("This form expired. Run /event again.")
                        .ephemeral(true),
                ),
            )
            .await?;
        return Ok(());
    };
    let submission = open_event_modal(
        ctx,
        interaction.id,
        user,
        Some(draft.input),
        async |response| interaction.create_response(ctx, response).await,
    )
    .await?;
    if let Some((interaction, input)) = submission {
        submit_create(ctx, data, &interaction, draft.options, input).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono_tz::Europe::Lisbon;
    use serenity::all::{ChannelId, GuildId};

    use super::*;

    const OWNER: UserId = UserId::new(1);
    const SOURCE: InteractionId = InteractionId::new(2);
    const OTHER_SOURCE: InteractionId = InteractionId::new(3);

    fn remember(cache: &RetryCache, user: UserId, source: InteractionId, title: &str) {
        cache
            .remember(
                user,
                source,
                CreateOptions {
                    guild_id: GuildId::new(4),
                    channel_id: ChannelId::new(5),
                    timezone: Lisbon,
                    reminder_minutes: Some(60),
                },
                EventModal {
                    title: title.to_owned(),
                    when: "friday 8pm".to_owned(),
                    duration: None,
                    location: None,
                    description: None,
                },
            )
            .unwrap();
    }

    #[test]
    fn owner_can_take_draft_once() {
        let cache = RetryCache::default();
        remember(&cache, OWNER, SOURCE, "Game night");

        let draft = cache.take(OWNER, SOURCE).unwrap().unwrap();
        assert_eq!(draft.source_id, SOURCE);
        assert_eq!(draft.input.title, "Game night");
        assert_eq!(draft.options.timezone, Lisbon);
        assert!(cache.take(OWNER, SOURCE).unwrap().is_none());
    }

    #[test]
    fn rejects_wrong_user_without_consuming_the_draft() {
        let cache = RetryCache::default();
        remember(&cache, OWNER, SOURCE, "Game night");

        assert!(cache.take(UserId::new(6), SOURCE).unwrap().is_none());
        assert!(cache.take(OWNER, SOURCE).unwrap().is_some());
    }

    #[test]
    fn rejects_wrong_token_without_consuming_the_draft() {
        let cache = RetryCache::default();
        remember(&cache, OWNER, SOURCE, "Game night");

        assert!(cache.take(OWNER, OTHER_SOURCE).unwrap().is_none());
        assert!(cache.take(OWNER, SOURCE).unwrap().is_some());
    }

    #[test]
    fn rejects_expired_draft_and_prunes_it_on_remember() {
        let cache = RetryCache::default();
        remember(&cache, OWNER, SOURCE, "Game night");
        cache
            .drafts
            .lock()
            .unwrap()
            .get_mut(&OWNER)
            .unwrap()
            .expires_at = Instant::now();

        assert!(cache.take(OWNER, SOURCE).unwrap().is_none());
        remember(&cache, UserId::new(6), OTHER_SOURCE, "Movie night");
        assert!(!cache.drafts.lock().unwrap().contains_key(&OWNER));
    }

    #[test]
    fn replaces_older_draft_for_the_same_user() {
        let cache = RetryCache::default();
        remember(&cache, OWNER, SOURCE, "Game night");
        remember(&cache, OWNER, OTHER_SOURCE, "Movie night");

        assert!(cache.take(OWNER, SOURCE).unwrap().is_none());
        let draft = cache.take(OWNER, OTHER_SOURCE).unwrap().unwrap();
        assert_eq!(draft.input.title, "Movie night");
    }

    #[test]
    fn returns_errors_for_a_poisoned_cache() {
        let cache = RetryCache::default();
        let draft = {
            remember(&cache, OWNER, SOURCE, "Game night");
            cache.take(OWNER, SOURCE).unwrap().unwrap()
        };
        let result = std::panic::catch_unwind(|| {
            let _guard = cache.drafts.lock().unwrap();
            panic!("Poison the cache lock");
        });

        assert!(result.is_err());
        assert!(
            cache
                .remember(OWNER, SOURCE, draft.options, draft.input)
                .is_err()
        );
        assert!(cache.take(OWNER, SOURCE).is_err());
    }
}

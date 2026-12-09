use std::{sync::atomic::Ordering, time::Duration};

use anyhow::Context as _;
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use poise::Modal;
use serenity::{
    all::{
        AutoArchiveDuration, ButtonStyle, ChannelId, Context, CreateButton,
        CreateInteractionResponse, CreateInteractionResponseMessage, CreateMessage, CreateThread,
        EditInteractionResponse, GuildId, InteractionId, ModalInteraction, UserId,
    },
    collector::ModalInteractionCollector,
    futures::StreamExt as _,
};

use crate::{
    CommandContext, Data, Error,
    db::{
        events::{self, Event, EventDetails, NewEvent},
        rsvps::{self, RsvpStatus},
        settings,
    },
    interactions::ComponentId,
    render,
    timeparse::{self, TimeParseError},
};

use super::{ReminderChoice, settings::autocomplete_timezone};

#[derive(Clone, Debug, poise::Modal)]
#[name = "Event"]
pub struct EventModal {
    #[name = "Title"]
    #[max_length = 100]
    pub title: String,
    #[name = "When"]
    #[placeholder = "friday 8pm"]
    pub when: String,
    #[name = "Duration"]
    #[placeholder = "3h"]
    pub duration: Option<String>,
    #[name = "Location"]
    #[max_length = 1024]
    pub location: Option<String>,
    #[name = "Description"]
    #[paragraph]
    pub description: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct CreateOptions {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub timezone: Tz,
    pub reminder_minutes: Option<i32>,
}

/// Open the event form with the selected timezone and reminder, or the guild defaults.
///
/// If no events channel is set, reply: "An admin must run `/settings` first."
#[poise::command(
    slash_command,
    guild_only,
    ephemeral,
    install_context = "Guild",
    interaction_context = "Guild"
)]
pub async fn event(
    ctx: CommandContext<'_>,
    #[description = "IANA timezone for this event"]
    #[autocomplete = "autocomplete_timezone"]
    timezone: Option<String>,
    #[description = "Reminder before this event"] reminder: Option<ReminderChoice>,
) -> Result<(), Error> {
    let guild_id = ctx.guild_id().context("An event requires a guild")?;
    let settings = settings::get_or_create(&ctx.data().pool, guild_id).await?;
    let Some(channel_id) = settings.events_channel_id else {
        ctx.say("An admin must run `/settings` first.").await?;
        return Ok(());
    };
    let timezone = match timezone {
        Some(name) => match name.parse() {
            Ok(timezone) => timezone,
            Err(_) => {
                ctx.say(format!("Unknown timezone: {name}")).await?;
                return Ok(());
            }
        },
        None => settings.default_tz,
    };
    let reminder_minutes = match reminder {
        Some(choice) => choice.minutes(),
        None => settings.default_reminder_minutes,
    };
    let options = CreateOptions {
        guild_id,
        channel_id,
        timezone,
        reminder_minutes,
    };

    let serenity_ctx = ctx.serenity_context();
    let submission = open_event_modal(
        serenity_ctx,
        ctx.interaction.id,
        ctx.author().id,
        None,
        async |response| {
            ctx.interaction
                .create_response(serenity_ctx, response)
                .await?;
            ctx.has_sent_initial_response.store(true, Ordering::SeqCst);
            Ok(())
        },
    )
    .await?;
    if let Some((interaction, input)) = submission {
        submit_create(serenity_ctx, ctx.data(), &interaction, options, input).await?;
    }
    Ok(())
}

pub(crate) async fn open_event_modal(
    ctx: &Context,
    opening_id: InteractionId,
    user: UserId,
    defaults: Option<EventModal>,
    respond: impl AsyncFnOnce(CreateInteractionResponse) -> serenity::Result<()>,
) -> Result<Option<(ModalInteraction, EventModal)>, Error> {
    let custom_id = format!("event-form:{opening_id}");
    let mut submissions = ModalInteractionCollector::new(&ctx.shard)
        .custom_ids(vec![custom_id.clone()])
        .author_id(user)
        .timeout(Duration::from_secs(15 * 60))
        .stream();
    respond(EventModal::create(defaults, custom_id)).await?;

    submissions
        .next()
        .await
        .map(|modal| {
            let input = EventModal::parse(modal.data.clone()).map_err(Error::msg)?;
            Ok((modal, input))
        })
        .transpose()
}

/// Validate a submitted event form. On invalid input, store a retry draft and
/// reply with a Try again button. Otherwise post the event and set up its thread.
pub async fn submit_create(
    ctx: &Context,
    data: &Data,
    interaction: &ModalInteraction,
    options: CreateOptions,
    input: EventModal,
) -> Result<(), Error> {
    let creator_id = interaction.user.id;
    let details = match parse_event_details(&input, options.timezone, Utc::now()) {
        Ok(details) => details,
        Err(error) => {
            data.retry_cache
                .remember(creator_id, interaction.id, options, input)?;
            let button = CreateButton::new(ComponentId::Retry(interaction.id).to_string())
                .label("Try again")
                .style(ButtonStyle::Primary);
            interaction
                .create_response(
                    ctx,
                    CreateInteractionResponse::Message(
                        CreateInteractionResponseMessage::new()
                            .content(error.to_string())
                            .ephemeral(true)
                            .button(button),
                    ),
                )
                .await?;
            return Ok(());
        }
    };

    interaction.defer_ephemeral(ctx).await?;
    let new_event = NewEvent {
        guild_id: options.guild_id,
        channel_id: options.channel_id,
        creator_id,
        details,
        tz: options.timezone,
        reminder_minutes: options.reminder_minutes,
    };
    if let Err(error) = create_event(ctx, data, interaction, &new_event).await {
        tracing::error!(interaction_id = %interaction.id, error = %format_args!("{error:#}"), "Could not create the event");
        interaction
            .edit_response(
                ctx,
                EditInteractionResponse::new().content("Could not create the event. Try again."),
            )
            .await
            .context("Could not update the deferred event form response")?;
    }
    Ok(())
}

async fn create_event(
    ctx: &Context,
    data: &Data,
    interaction: &ModalInteraction,
    new_event: &NewEvent,
) -> Result<(), Error> {
    let event = events::insert(&data.pool, new_event)
        .await
        .context("Could not insert the event")?;
    let link = match publish_event(ctx, data, &event).await {
        Ok(link) => link,
        Err(error) => {
            if let Err(error) = events::delete(&data.pool, event.guild_id, event.id).await {
                tracing::error!(event_id = event.id, %error, "Could not delete the event row");
            }
            return Err(error.context(format!("Could not publish event {}", event.id)));
        }
    };
    interaction
        .edit_response(
            ctx,
            EditInteractionResponse::new().content(format!("Event created: {link}")),
        )
        .await
        .context("Could not send the event confirmation")?;
    Ok(())
}

async fn publish_event(ctx: &Context, data: &Data, event: &Event) -> Result<String, Error> {
    let creator_rsvp = rsvps::upsert(
        &data.pool,
        event.guild_id,
        event.id,
        event.creator_id,
        RsvpStatus::Going,
    )
    .await
    .context("Could not save the creator's RSVP")?
    .context("Event is no longer scheduled")?;

    let post = CreateMessage::new()
        .embed(render::event_embed(event, &[creator_rsvp]))
        .components(render::event_buttons(event.id, event.status));
    let message = event
        .channel_id
        .send_message(ctx, post)
        .await
        .context("Could not post the event message")?;

    let thread_name: String = event.title.chars().take(100).collect();
    let thread = CreateThread::new(thread_name).auto_archive_duration(AutoArchiveDuration::OneWeek);
    let thread_id = match event
        .channel_id
        .create_thread_from_message(ctx, message.id, thread)
        .await
    {
        Ok(thread) => Some(thread.id),
        Err(error) => {
            tracing::warn!(event_id = event.id, %error, "Could not create the event thread");
            None
        }
    };
    if let Err(error) = events::set_discord_ids(&data.pool, event.id, message.id, thread_id).await {
        if let Some(thread_id) = thread_id
            && let Err(error) = thread_id.delete(ctx).await
        {
            tracing::error!(event_id = event.id, %thread_id, %error, "Could not delete the event thread");
        }
        if let Err(error) = event.channel_id.delete_message(ctx, message.id).await {
            tracing::error!(event_id = event.id, message_id = %message.id, %error, "Could not delete the event message");
        }
        return Err(Error::new(error).context("Could not save the event message and thread IDs"));
    }
    if let Some(thread_id) = thread_id
        && let Err(error) = thread_id.add_thread_member(ctx, event.creator_id).await
    {
        tracing::warn!(event_id = event.id, %thread_id, %error, "Could not add the creator to the thread");
    }

    Ok(message.id.link(event.channel_id, Some(event.guild_id)))
}

pub fn parse_event_details(
    input: &EventModal,
    timezone: Tz,
    now: DateTime<Utc>,
) -> Result<EventDetails, TimeParseError> {
    let starts_at = timeparse::parse_when(input.when.trim(), timezone, now)?;
    let duration_minutes = timeparse::parse_duration(trim_optional(input.duration.as_deref()))?;
    Ok(EventDetails {
        title: trim_optional(Some(&input.title))
            .unwrap_or("Event")
            .to_owned(),
        description: trim_optional(input.description.as_deref()).map(str::to_owned),
        location: trim_optional(input.location.as_deref()).map(str::to_owned),
        starts_at,
        duration_minutes,
    })
}

fn trim_optional(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use chrono_tz::America::New_York;

    use super::*;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 9, 12, 0, 0).unwrap()
    }

    fn input() -> EventModal {
        EventModal {
            title: " Game night  ".to_owned(),
            when: " 2026-12-20 21:00 ".to_owned(),
            duration: Some(" 3h ".to_owned()),
            location: Some(" Town square ".to_owned()),
            description: Some(" Bring a map. \n".to_owned()),
        }
    }

    #[test]
    fn parses_and_trims_event_fields() {
        let details = parse_event_details(&input(), New_York, now()).unwrap();

        assert_eq!(details.title, "Game night");
        assert_eq!(
            details.starts_at,
            Utc.with_ymd_and_hms(2026, 12, 21, 2, 0, 0).unwrap()
        );
        assert_eq!(details.duration_minutes, Some(180));
        assert_eq!(details.location.as_deref(), Some("Town square"));
        assert_eq!(details.description.as_deref(), Some("Bring a map."));
    }

    #[test]
    fn uses_event_as_the_title_when_blank() {
        let input = EventModal {
            title: " \t ".to_owned(),
            ..input()
        };
        let details = parse_event_details(&input, New_York, now()).unwrap();

        assert_eq!(details.title, "Event");
    }

    #[test]
    fn drops_blank_optional_fields() {
        let input = EventModal {
            duration: Some(" ".to_owned()),
            location: Some(" \t".to_owned()),
            description: Some("\n ".to_owned()),
            ..input()
        };
        let details = parse_event_details(&input, New_York, now()).unwrap();

        assert_eq!(details.duration_minutes, None);
        assert_eq!(details.location, None);
        assert_eq!(details.description, None);
    }

    #[test]
    fn rejects_invalid_when() {
        let input = EventModal {
            when: "not a date".to_owned(),
            ..input()
        };
        assert_eq!(
            parse_event_details(&input, New_York, now()).unwrap_err(),
            TimeParseError::InvalidWhen
        );
    }

    #[test]
    fn rejects_past_date() {
        let input = EventModal {
            when: "2026-12-01 21:00".to_owned(),
            ..input()
        };
        assert_eq!(
            parse_event_details(&input, New_York, now()).unwrap_err(),
            TimeParseError::NotFuture
        );
    }

    #[test]
    fn rejects_bad_duration() {
        let input = EventModal {
            duration: Some("30s".to_owned()),
            ..input()
        };
        assert_eq!(
            parse_event_details(&input, New_York, now()).unwrap_err(),
            TimeParseError::InvalidDuration
        );
    }
}

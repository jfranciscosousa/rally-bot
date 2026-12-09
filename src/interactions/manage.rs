use std::time::Duration;

use chrono::{DateTime, Timelike, Utc};
use poise::Modal;
use serenity::{
    all::{
        ButtonStyle, ComponentInteraction, Context, CreateActionRow, CreateButton,
        CreateInteractionResponse, CreateInteractionResponseFollowup,
        CreateInteractionResponseMessage, EditInteractionResponse, EditMessage, EditThread,
        ModalInteraction, Permissions, UserId,
    },
    collector::ModalInteractionCollector,
    futures::StreamExt as _,
};

use crate::{
    Data, Error,
    commands::event::{EventModal, parse_event_details},
    db::{
        EventId, EventStatus,
        events::{self, Event, EventDetails},
        rsvps,
    },
    interactions::ComponentId,
    render, scheduler,
    timeparse::TimeParseError,
};

const NOT_ALLOWED: &str = "Only the creator or an admin can manage this event.";

/// Allow the creator or a member with the Administrator permission.
pub fn can_manage(creator: UserId, actor: UserId, permissions: Option<Permissions>) -> bool {
    actor == creator || permissions.is_some_and(|p| p.contains(Permissions::ADMINISTRATOR))
}

fn ephemeral(text: impl Into<String>) -> CreateInteractionResponseMessage {
    CreateInteractionResponseMessage::new()
        .content(text)
        .ephemeral(true)
}

async fn reply(ctx: &Context, interaction: &ComponentInteraction, text: &str) -> Result<(), Error> {
    interaction
        .create_response(ctx, CreateInteractionResponse::Message(ephemeral(text)))
        .await?;
    Ok(())
}

async fn authorize(
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
) -> Result<Event, &'static str> {
    let guild_id = interaction.guild_id.ok_or("Use this in a server.")?;
    let event = match events::get(&data.pool, guild_id, event_id).await {
        Ok(Some(event)) => event,
        Ok(None) => return Err("This event no longer exists."),
        Err(error) => {
            tracing::error!(event_id, %error, "Could not load the event");
            return Err("Could not load the event.");
        }
    };
    let permissions = interaction.member.as_ref().and_then(|m| m.permissions);
    if !can_manage(event.creator_id, interaction.user.id, permissions) {
        return Err(NOT_ALLOWED);
    }
    Ok(event)
}

pub async fn handle_manage(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
) -> Result<(), Error> {
    let event = match authorize(data, interaction, event_id).await {
        Ok(event) => event,
        Err(text) => return reply(ctx, interaction, text).await,
    };
    if event.status == EventStatus::Cancelled {
        return reply(ctx, interaction, "This event is cancelled.").await;
    }
    let buttons = CreateActionRow::Buttons(vec![
        CreateButton::new(ComponentId::Edit(event_id).to_string())
            .label("Edit")
            .style(ButtonStyle::Primary),
        CreateButton::new(ComponentId::Cancel(event_id).to_string())
            .label("Cancel event")
            .style(ButtonStyle::Danger),
    ]);
    interaction
        .create_response(
            ctx,
            CreateInteractionResponse::Message(
                ephemeral("Manage this event:").components(vec![buttons]),
            ),
        )
        .await?;
    Ok(())
}

fn format_duration(minutes: i32) -> Option<String> {
    if minutes <= 0 {
        return None;
    }
    let (hours, rest) = (minutes / 60, minutes % 60);
    Some(match (hours, rest) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    })
}

fn prefill(event: &Event) -> EventModal {
    EventModal {
        title: event.title.clone(),
        when: event
            .starts_at
            .with_timezone(&event.tz)
            .format("%Y-%m-%d %H:%M")
            .to_string(),
        duration: event.duration_minutes.and_then(format_duration),
        location: event.location.clone(),
        description: event.description.clone(),
    }
}

fn parse_edit_details(
    input: &EventModal,
    event: &Event,
    now: DateTime<Utc>,
) -> Result<EventDetails, TimeParseError> {
    let mut details = parse_event_details(input, event.tz, now)?;
    let prefilled_minute = event
        .starts_at
        .with_second(0)
        .and_then(|time| time.with_nanosecond(0));
    if Some(details.starts_at) == prefilled_minute {
        details.starts_at = event.starts_at;
    }
    Ok(details)
}

pub async fn handle_edit(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
) -> Result<(), Error> {
    let event = match authorize(data, interaction, event_id).await {
        Ok(event) => event,
        Err(text) => return reply(ctx, interaction, text).await,
    };
    if event.status != EventStatus::Scheduled {
        return reply(ctx, interaction, "Only scheduled events can be edited.").await;
    }

    let custom_id = format!("event-form:{}", interaction.id);
    // Register the collector before Discord can deliver a submission.
    let mut submissions = ModalInteractionCollector::new(&ctx.shard)
        .custom_ids(vec![custom_id.clone()])
        .author_id(interaction.user.id)
        .timeout(Duration::from_secs(15 * 60))
        .stream();
    interaction
        .create_response(ctx, EventModal::create(Some(prefill(&event)), custom_id))
        .await?;
    let Some(modal) = submissions.next().await else {
        return Ok(());
    };
    let permissions = modal.member.as_ref().and_then(|m| m.permissions);
    if !can_manage(event.creator_id, modal.user.id, permissions) {
        return reply_to_modal(ctx, &modal, NOT_ALLOWED).await;
    }

    let input = match EventModal::parse(modal.data.clone()) {
        Ok(input) => input,
        Err(error) => {
            tracing::warn!(event_id, %error, "Could not read the edit form");
            return reply_to_modal(ctx, &modal, "Could not read the edit form. Try again.").await;
        }
    };
    let details = match parse_edit_details(&input, &event, Utc::now()) {
        Ok(details) => details,
        Err(error) => {
            tracing::debug!(event_id, %error, "Invalid event details");
            return reply_to_modal(ctx, &modal, &error.to_string()).await;
        }
    };

    if let Err(error) = modal.defer_ephemeral(ctx).await {
        tracing::error!(event_id, %error, "Could not defer the edit form response");
        return reply_to_modal(ctx, &modal, "Could not update the event. Try again.").await;
    }
    let text = match apply_edit(ctx, data, &event, &details).await {
        Ok(text) => text,
        Err(error) => {
            tracing::error!(event_id, %error, "Could not edit the event");
            "Could not update the event."
        }
    };
    finish_edit_response(ctx, &modal, text).await
}

async fn reply_to_modal(ctx: &Context, modal: &ModalInteraction, text: &str) -> Result<(), Error> {
    if let Err(error) = modal
        .create_response(ctx, CreateInteractionResponse::Message(ephemeral(text)))
        .await
    {
        tracing::warn!(interaction_id = %modal.id, %error, "Could not reply to the edit form");
        return finish_edit_response(ctx, modal, text).await;
    }
    Ok(())
}

async fn finish_edit_response(
    ctx: &Context,
    modal: &ModalInteraction,
    text: &str,
) -> Result<(), Error> {
    if let Err(error) = modal
        .edit_response(ctx, EditInteractionResponse::new().content(text))
        .await
    {
        tracing::warn!(interaction_id = %modal.id, %error, "Could not edit the form response");
        modal
            .create_followup(
                ctx,
                CreateInteractionResponseFollowup::new()
                    .content(text)
                    .ephemeral(true),
            )
            .await?;
    }
    Ok(())
}

async fn apply_edit(
    ctx: &Context,
    data: &Data,
    opened_event: &Event,
    details: &EventDetails,
) -> Result<&'static str, Error> {
    // The event can end or change while the edit form is open.
    let current = events::get(&data.pool, opened_event.guild_id, opened_event.id).await?;
    let Some(current) = current.filter(|event| event.status == EventStatus::Scheduled) else {
        return Ok("This event can no longer be edited.");
    };
    let Some(event) = events::edit(&data.pool, current.guild_id, current.id, details).await? else {
        return Ok("This event can no longer be edited.");
    };
    let mut discord_failed = false;
    if let Err(error) = refresh_message(ctx, data, &event).await {
        tracing::error!(event_id = event.id, %error, "Could not refresh the edited event message");
        discord_failed = true;
    }
    if event.starts_at != current.starts_at
        && let Some(thread_id) = event.thread_id
        && let Err(error) = thread_id
            .say(
                ctx,
                format!("🕐 Time changed: <t:{}:F>", event.starts_at.timestamp()),
            )
            .await
    {
        tracing::warn!(event_id = event.id, %thread_id, %error, "Could not post the time change notice");
        discord_failed = true;
    }
    Ok(if discord_failed {
        "Event updated, but I could not update all Discord messages."
    } else {
        "Event updated."
    })
}

async fn refresh_message(ctx: &Context, data: &Data, event: &Event) -> Result<(), Error> {
    let rsvps = rsvps::list(&data.pool, event.id).await?;
    // Use the latest status in case the event was cancelled after the edit.
    let Some(event) = events::get(&data.pool, event.guild_id, event.id).await? else {
        return Ok(());
    };
    let Some(message_id) = event.message_id else {
        return Ok(());
    };
    event
        .channel_id
        .edit_message(
            ctx,
            message_id,
            EditMessage::new()
                .embed(render::event_embed(&event, &rsvps))
                .components(render::event_buttons(event.id, event.status)),
        )
        .await?;
    Ok(())
}

pub async fn handle_cancel(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
) -> Result<(), Error> {
    interaction
        .create_response(ctx, CreateInteractionResponse::Acknowledge)
        .await?;
    let event = match authorize(data, interaction, event_id).await {
        Ok(event) => event,
        Err(text) => return cancel_followup(ctx, interaction, text).await,
    };
    let event = match events::cancel(&data.pool, event.guild_id, event_id).await {
        Ok(Some(event)) => event,
        Ok(None) => {
            return cancel_followup(ctx, interaction, "This event is already cancelled.").await;
        }
        Err(error) => {
            tracing::error!(event_id, %error, "Could not cancel the event");
            return cancel_followup(ctx, interaction, "Could not cancel the event.").await;
        }
    };
    if let Err(error) = interaction
        .edit_response(
            ctx,
            EditInteractionResponse::new()
                .content("Event cancelled.")
                .components(vec![]),
        )
        .await
    {
        tracing::warn!(event_id, %error, "Could not update the Manage menu");
        if let Err(error) = cancel_followup(
            ctx,
            interaction,
            "Event cancelled, but I could not update the Manage menu.",
        )
        .await
        {
            tracing::warn!(event_id, %error, "Could not reply to the Cancel event button");
        }
    }

    let mut discord_failed = false;
    if let Err(error) = refresh_message(ctx, data, &event).await {
        tracing::error!(event_id, %error, "Could not update the cancelled event message");
        discord_failed = true;
    }
    if let Err(error) = scheduler::refresh_thread_controls(&*ctx.http, &event).await {
        tracing::warn!(event_id, %error, "Could not update the cancelled thread controls");
        discord_failed = true;
    }
    if let Some(thread_id) = event.thread_id {
        if let Err(error) = thread_id.say(ctx, "❌ This event was cancelled.").await {
            tracing::warn!(event_id, %thread_id, %error, "Could not post the cancellation notice");
            discord_failed = true;
        }
        if let Err(error) = thread_id
            .edit_thread(ctx, EditThread::new().archived(true).locked(true))
            .await
        {
            tracing::warn!(event_id, %thread_id, %error, "Could not archive and lock the event thread");
            discord_failed = true;
        }
    }
    if discord_failed {
        cancel_followup(
            ctx,
            interaction,
            "Event cancelled, but I could not update the event message or thread.",
        )
        .await?;
    }
    Ok(())
}

async fn cancel_followup(
    ctx: &Context,
    interaction: &ComponentInteraction,
    text: &str,
) -> Result<(), Error> {
    interaction
        .create_followup(
            ctx,
            CreateInteractionResponseFollowup::new()
                .content(text)
                .ephemeral(true),
        )
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use chrono_tz::{Europe::Lisbon, Tz};
    use serenity::all::{ChannelId, GuildId};

    use super::*;

    #[test]
    fn creator_admin_and_others() {
        let creator = UserId::new(1);
        let other = UserId::new(2);
        assert!(can_manage(creator, creator, None));
        assert!(can_manage(creator, other, Some(Permissions::ADMINISTRATOR)));
        assert!(!can_manage(creator, other, Some(Permissions::MANAGE_GUILD)));
        assert!(!can_manage(creator, other, None));
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(90).as_deref(), Some("1h 30m"));
        assert_eq!(format_duration(45).as_deref(), Some("45m"));
        assert_eq!(format_duration(180).as_deref(), Some("3h"));
        assert_eq!(format_duration(0), None);
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 6, 30, 12, 0, 0).unwrap()
    }

    fn sample(tz: Tz, duration_minutes: Option<i32>) -> Event {
        let starts_at = Utc.with_ymd_and_hms(2026, 7, 1, 19, 30, 0).unwrap();
        Event {
            id: 1,
            guild_id: GuildId::new(1),
            channel_id: ChannelId::new(1),
            message_id: None,
            thread_id: None,
            thread_controls_message_id: None,
            creator_id: UserId::new(1),
            title: "Game night".to_owned(),
            description: Some("Bring snacks".to_owned()),
            location: Some("Lisbon".to_owned()),
            starts_at,
            duration_minutes,
            tz,
            reminder_minutes: None,
            status: EventStatus::Scheduled,
            reminded_at: None,
            archived_at: None,
            created_at: now(),
            updated_at: now(),
        }
    }

    #[test]
    fn prefill_uses_event_timezone_and_round_trips() {
        let event = sample(Lisbon, Some(90));
        let form = prefill(&event);
        assert_eq!(form.when, "2026-07-01 20:30");
        assert_eq!(form.duration.as_deref(), Some("1h 30m"));

        let details = parse_edit_details(&form, &event, now()).unwrap();
        assert_eq!(details.starts_at, event.starts_at);
        assert_eq!(details.duration_minutes, event.duration_minutes);
        assert_eq!(details.title, event.title);
        assert_eq!(details.location, event.location);
        assert_eq!(details.description, event.description);
    }

    #[test]
    fn title_only_edit_preserves_start_time_with_seconds() {
        let mut event = sample(Lisbon, Some(90));
        event.starts_at = event.starts_at.with_second(42).unwrap();
        let mut form = prefill(&event);
        form.title = "Board games".to_owned();

        let details = parse_edit_details(&form, &event, now()).unwrap();
        assert_eq!(details.title, "Board games");
        assert_eq!(details.starts_at, event.starts_at);

        form.when = "2026-07-01 20:31".to_owned();
        let details = parse_edit_details(&form, &event, now()).unwrap();
        assert_eq!(
            details.starts_at,
            Utc.with_ymd_and_hms(2026, 7, 1, 19, 31, 0).unwrap()
        );
    }

    #[test]
    fn prefill_without_duration_is_empty() {
        assert_eq!(prefill(&sample(chrono_tz::UTC, None)).duration, None);
    }
}

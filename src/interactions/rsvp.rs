use anyhow::Context as _;
use serenity::all::{
    ChannelId, ComponentInteraction, Context, CreateInteractionResponse,
    CreateInteractionResponseFollowup,
};

use crate::{
    Data, Error,
    db::{EventId, RsvpStatus, events, rsvps},
    scheduler,
};

/// Save the RSVP, refresh both event posts, and add Going and Maybe users to the thread.
pub async fn handle(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
    status: RsvpStatus,
) -> Result<(), Error> {
    interaction
        .create_response(ctx, CreateInteractionResponse::Acknowledge)
        .await?;
    match update_rsvp(ctx, data, interaction, event_id, status).await {
        Ok(Some(thread_id)) => {
            let user_id = interaction.user.id;
            if let Err(error) = thread_id.add_thread_member(ctx, user_id).await {
                tracing::warn!(event_id, %thread_id, %user_id, %error, "Could not add the user to the event thread");
            }
        }
        Ok(None) => {}
        Err(error) => {
            tracing::error!(event_id, interaction_id = %interaction.id, error = %format_args!("{error:#}"), "Could not process the RSVP");
            reply_ephemeral(ctx, interaction, "Could not process your RSVP. Try again.")
                .await
                .context("Could not send the RSVP failure response")?;
        }
    }
    Ok(())
}

async fn update_rsvp(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
    status: RsvpStatus,
) -> Result<Option<ChannelId>, Error> {
    let guild_id = interaction.guild_id.context("RSVP requires a guild")?;
    let saved = rsvps::upsert(&data.pool, guild_id, event_id, interaction.user.id, status).await?;
    if saved.is_none() {
        reply_ephemeral(ctx, interaction, "This event is closed for RSVPs.").await?;
        return Ok(None);
    }

    if let Err(error) = scheduler::refresh_event_posts(&data.pool, &*ctx.http, event_id).await {
        tracing::warn!(event_id, %error, "Could not refresh the event posts after an RSVP");
        reply_ephemeral(
            ctx,
            interaction,
            "RSVP saved, but I could not update both event posts.",
        )
        .await?;
    }

    if matches!(status, RsvpStatus::Going | RsvpStatus::Maybe) {
        let event = events::get(&data.pool, guild_id, event_id).await?;
        Ok(event.and_then(|event| event.thread_id))
    } else {
        Ok(None)
    }
}

async fn reply_ephemeral(
    ctx: &Context,
    interaction: &ComponentInteraction,
    content: &str,
) -> serenity::Result<()> {
    interaction
        .create_followup(
            ctx,
            CreateInteractionResponseFollowup::new()
                .content(content)
                .ephemeral(true),
        )
        .await?;
    Ok(())
}

use anyhow::Context as _;
use serenity::all::{
    ChannelId, ComponentInteraction, Context, CreateInteractionResponse,
    CreateInteractionResponseMessage,
};

use crate::{
    Data, Error,
    db::{EventId, RsvpStatus, events, rsvps},
    render,
};

/// Save the RSVP and update the embed in the interaction response. Add Going
/// and Maybe users to the thread if it exists. Do not remove anyone.
pub async fn handle(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
    status: RsvpStatus,
) -> Result<(), Error> {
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
    let event = if saved.is_some() {
        events::get(&data.pool, guild_id, event_id).await?
    } else {
        None
    };
    let Some(event) = event else {
        reply_ephemeral(ctx, interaction, "This event is closed for RSVPs.").await?;
        return Ok(None);
    };

    let rsvps = rsvps::list(&data.pool, event_id).await?;
    interaction
        .create_response(
            ctx,
            CreateInteractionResponse::UpdateMessage(
                CreateInteractionResponseMessage::new()
                    .embed(render::event_embed(&event, &rsvps))
                    .components(render::event_buttons(event.id, event.status)),
            ),
        )
        .await?;

    Ok(event
        .thread_id
        .filter(|_| matches!(status, RsvpStatus::Going | RsvpStatus::Maybe)))
}

async fn reply_ephemeral(
    ctx: &Context,
    interaction: &ComponentInteraction,
    content: &str,
) -> serenity::Result<()> {
    interaction
        .create_response(
            ctx,
            CreateInteractionResponse::Message(
                CreateInteractionResponseMessage::new()
                    .content(content)
                    .ephemeral(true),
            ),
        )
        .await
}

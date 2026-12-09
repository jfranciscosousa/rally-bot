use anyhow::Context as _;
use chrono::Utc;
use serenity::all::{CreateAllowedMentions, EditInteractionResponse, GuildId};

use crate::{
    CommandContext, Error,
    db::events::{UpcomingEvent, list_upcoming},
};

/// List upcoming events with their start times, Going counts, and message links.
#[poise::command(
    slash_command,
    guild_only,
    ephemeral,
    install_context = "Guild",
    interaction_context = "Guild"
)]
pub async fn events(ctx: CommandContext<'_>) -> Result<(), Error> {
    let guild_id = ctx.guild_id().context("/events requires a guild")?;
    ctx.defer_ephemeral().await?;
    if let Err(error) = show_upcoming(ctx, guild_id).await {
        tracing::error!(%guild_id, error = %format_args!("{error:#}"), "Could not list upcoming events");
        ctx.interaction
            .edit_response(
                ctx.serenity_context(),
                EditInteractionResponse::new()
                    .content("Could not list upcoming events. Try again."),
            )
            .await
            .context("Could not update the deferred /events response")?;
    }
    Ok(())
}

async fn show_upcoming(ctx: CommandContext<'_>, guild_id: GuildId) -> Result<(), Error> {
    let events = list_upcoming(&ctx.data().pool, guild_id, Utc::now(), 10).await?;
    ctx.interaction
        .edit_response(
            ctx.serenity_context(),
            EditInteractionResponse::new()
                .content(format_events(&events))
                .allowed_mentions(CreateAllowedMentions::new()),
        )
        .await?;
    Ok(())
}

fn event_line(upcoming: &UpcomingEvent) -> Option<String> {
    let event = &upcoming.event;
    let message_id = event.message_id?;
    let mut title = String::new();
    for ch in event.title.chars().take(80) {
        match ch {
            '\r' | '\n' => title.push(' '),
            '\\' | '*' | '_' | '~' | '`' | '|' | '[' | ']' | '<' => {
                title.push('\\');
                title.push(ch);
            }
            _ => title.push(ch),
        }
    }
    Some(format!(
        "**{title}** <t:{}:R> · ✅ {} · [Open](https://discord.com/channels/{}/{}/{message_id})",
        event.starts_at.timestamp(),
        upcoming.going_count,
        event.guild_id,
        event.channel_id,
    ))
}

fn format_events(events: &[UpcomingEvent]) -> String {
    let mut reply = String::new();
    let mut length = 0;
    for line in events.iter().filter_map(event_line) {
        let separator_length = usize::from(!reply.is_empty());
        length += separator_length + line.encode_utf16().count();
        if length >= 2000 {
            break;
        }
        if separator_length != 0 {
            reply.push('\n');
        }
        reply.push_str(&line);
    }
    if reply.is_empty() {
        "No upcoming events.".to_owned()
    } else {
        reply
    }
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use serenity::all::{ChannelId, MessageId, UserId};

    use super::*;
    use crate::db::{Event, EventStatus};

    fn upcoming(title: &str) -> UpcomingEvent {
        let time = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        UpcomingEvent {
            event: Event {
                id: 1,
                guild_id: GuildId::new(12),
                channel_id: ChannelId::new(34),
                message_id: Some(MessageId::new(56)),
                thread_id: None,
                thread_controls_message_id: None,
                creator_id: UserId::new(78),
                title: title.to_owned(),
                description: None,
                location: None,
                starts_at: time,
                duration_minutes: None,
                tz: chrono_tz::UTC,
                reminder_minutes: None,
                status: EventStatus::Scheduled,
                reminded_at: None,
                archived_at: None,
                created_at: time,
                updated_at: time,
            },
            going_count: 7,
        }
    }

    #[test]
    fn formats_each_event_on_one_line() {
        let raid =
            "**Raid** <t:1800000000:R> · ✅ 7 · [Open](https://discord.com/channels/12/34/56)";
        let test =
            "**Test** <t:1800000000:R> · ✅ 7 · [Open](https://discord.com/channels/12/34/56)";
        assert_eq!(
            format_events(&[upcoming("Raid"), upcoming("Test")]),
            format!("{raid}\n{test}")
        );
    }

    #[test]
    fn keeps_title_text_in_one_bold_span() {
        let line = event_line(&upcoming("Raid *night*\nnow")).unwrap();
        assert!(line.starts_with(r"**Raid \*night\* now** "));
    }

    #[test]
    fn truncates_titles_at_eighty_characters() {
        let line = event_line(&upcoming(&"🗺".repeat(81))).unwrap();
        assert!(line.starts_with(&format!("**{}** ", "🗺".repeat(80))));
    }

    #[test]
    fn reports_an_empty_list() {
        assert_eq!(format_events(&[]), "No upcoming events.");
    }

    #[test]
    fn stops_at_the_length_limit_without_cutting_a_line() {
        let event = upcoming(&"🗺".repeat(80));
        let line = event_line(&event).unwrap();
        let reply = format_events(&vec![event; 10]);
        assert!(reply.encode_utf16().count() < 2000);
        assert!(reply.encode_utf16().count() + 1 + line.encode_utf16().count() >= 2000);
        assert!(reply.lines().all(|actual| actual == line));
    }
}

use chrono::{DateTime, TimeDelta, Utc};
use poise::CreateReply;
use serenity::all::{
    ActionRowComponent, ButtonKind, ChannelId, ComponentInteraction, Context, CreateActionRow,
    CreateAttachment, CreateButton, EditInteractionResponse, GuildId, Message, MessageId,
};
use sqlx::PgPool;
use url::form_urlencoded;

use crate::{
    CommandContext, Data, Error,
    db::{Event, EventId, EventStatus, events},
    interactions::ComponentId,
};

const NOT_AN_EVENT: &str = "Use this on a Rally event post.";
const GOOGLE_TEMPLATE: &str = "https://calendar.google.com/calendar/render?";
const DISCORD_BUTTON_URL_LIMIT: usize = 512;
const DEFAULT_DURATION_MINUTES: i32 = 60;

#[poise::command(
    context_menu_command = "Add to calendar",
    guild_only,
    ephemeral,
    install_context = "Guild",
    interaction_context = "Guild"
)]
pub async fn add_to_calendar(ctx: CommandContext<'_>, message: Message) -> Result<(), Error> {
    ctx.defer_ephemeral().await?;
    let reply = match (ctx.guild_id(), event_id_from_post(&message)) {
        (Some(guild_id), Some(event_id)) if message.author.id == ctx.framework.bot_id => {
            load_reply(&ctx.data().pool, guild_id, event_id, &message).await
        }
        _ => private_reply(NOT_AN_EVENT),
    };
    ctx.interaction
        .edit_response(
            ctx.serenity_context(),
            reply.to_slash_initial_response_edit(EditInteractionResponse::new()),
        )
        .await?;
    Ok(())
}

pub async fn handle_button(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
) -> Result<(), Error> {
    interaction.defer_ephemeral(ctx).await?;
    let reply = match interaction.guild_id {
        Some(guild_id) => load_reply(&data.pool, guild_id, event_id, &interaction.message).await,
        None => private_reply(NOT_AN_EVENT),
    };
    interaction
        .edit_response(
            ctx,
            reply.to_slash_initial_response_edit(EditInteractionResponse::new()),
        )
        .await?;
    Ok(())
}

fn private_reply(content: impl Into<String>) -> CreateReply {
    CreateReply::new().content(content).ephemeral(true)
}

fn event_id_from_post(message: &Message) -> Option<EventId> {
    message
        .components
        .iter()
        .flat_map(|row| &row.components)
        .find_map(|component| {
            let ActionRowComponent::Button(button) = component else {
                return None;
            };
            let ButtonKind::NonLink { custom_id, .. } = &button.data else {
                return None;
            };
            match ComponentId::parse(custom_id)? {
                ComponentId::Manage(id) | ComponentId::Calendar(id) | ComponentId::Rsvp(id, _) => {
                    Some(id)
                }
                _ => None,
            }
        })
}

async fn load_reply(
    pool: &PgPool,
    guild_id: GuildId,
    event_id: EventId,
    message: &Message,
) -> CreateReply {
    let event = match events::get(pool, guild_id, event_id).await {
        Ok(Some(event)) => event,
        Ok(None) => return private_reply(NOT_AN_EVENT),
        Err(error) => {
            tracing::error!(event_id, %error, "Could not load the event for calendar export");
            return private_reply("Could not load the event. Try again.");
        }
    };
    export_reply(&event, message.channel_id, message.id)
}

fn export_reply(event: &Event, channel_id: ChannelId, message_id: MessageId) -> CreateReply {
    let Some(parent_id) = event.message_id else {
        return private_reply(NOT_AN_EVENT);
    };
    let source = (channel_id, message_id);
    if source != (event.channel_id, parent_id)
        && event.thread_id.zip(event.thread_controls_message_id) != Some(source)
    {
        return private_reply(NOT_AN_EVENT);
    }
    match event.status {
        EventStatus::Cancelled => return private_reply("This event is cancelled."),
        EventStatus::Ended => return private_reply("This event has ended."),
        EventStatus::Scheduled => {}
    }

    let duration = event.duration_minutes.filter(|minutes| *minutes > 0);
    let minutes = duration.unwrap_or(DEFAULT_DURATION_MINUTES);
    let Some(end) = event
        .starts_at
        .checked_add_signed(TimeDelta::minutes(i64::from(minutes)))
    else {
        return private_reply("Could not export this event's time.");
    };
    let link = parent_id.link(event.channel_id, Some(event.guild_id));
    let mut text = format!(
        "**Add to calendar** · <t:{}:F>\nOpen or import the attached `.ics` file in your calendar app.",
        event.starts_at.timestamp(),
    );
    if duration.is_none() {
        text.push_str("\nNo duration was set. The export uses 1 hour.");
    }
    text.push_str("\nLater changes in Discord do not sync to your calendar.");
    let mut reply = private_reply(text).attachment(CreateAttachment::bytes(
        icalendar(event, end, parent_id, &link),
        format!("rally-event-{}.ics", event.id),
    ));
    if let Some(url) = google_url(event, end, &link) {
        reply = reply.components(vec![CreateActionRow::Buttons(vec![
            CreateButton::new_link(url).label("Google Calendar"),
        ])]);
    }
    reply
}

fn date(time: DateTime<Utc>) -> String {
    time.format("%Y%m%dT%H%M%SZ").to_string()
}

fn google_url(event: &Event, end: DateTime<Utc>, link: &str) -> Option<String> {
    let details = match &event.description {
        Some(description) => format!("{description}\n\n{link}"),
        None => link.to_owned(),
    };
    let mut query =
        form_urlencoded::Serializer::for_suffix(GOOGLE_TEMPLATE.to_owned(), GOOGLE_TEMPLATE.len());
    query.extend_pairs([
        ("action", "TEMPLATE"),
        ("text", &event.title),
        ("dates", &format!("{}/{}", date(event.starts_at), date(end))),
        ("details", &details),
    ]);
    if let Some(location) = &event.location {
        query.append_pair("location", location);
    }
    let url = query.finish();
    (url.len() <= DISCORD_BUTTON_URL_LIMIT).then_some(url)
}

fn icalendar(event: &Event, end: DateTime<Utc>, parent_id: MessageId, link: &str) -> String {
    let mut calendar = String::new();
    for line in [
        "BEGIN:VCALENDAR".to_owned(),
        "VERSION:2.0".to_owned(),
        "PRODID:-//Rally//Discord Event//EN".to_owned(),
        "BEGIN:VEVENT".to_owned(),
        format!("UID:rally-{parent_id}@rally.invalid"),
        format!("DTSTAMP:{}", date(event.updated_at)),
        format!("DTSTART:{}", date(event.starts_at)),
        format!("DTEND:{}", date(end)),
        format!("SUMMARY:{}", escape_text(&event.title)),
        format!("URL:{link}"),
    ] {
        fold_line(&mut calendar, &line);
    }
    if let Some(description) = &event.description {
        fold_line(
            &mut calendar,
            &format!("DESCRIPTION:{}", escape_text(description)),
        );
    }
    if let Some(location) = &event.location {
        fold_line(
            &mut calendar,
            &format!("LOCATION:{}", escape_text(location)),
        );
    }
    calendar.push_str("END:VEVENT\r\nEND:VCALENDAR\r\n");
    calendar
}

fn escape_text(text: &str) -> String {
    let mut escaped = String::new();
    for ch in text.replace("\r\n", "\n").chars() {
        match ch {
            '\n' | '\r' => escaped.push_str("\\n"),
            '\\' | ';' | ',' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            ch if !ch.is_control() || ch == '\t' => escaped.push(ch),
            _ => {}
        }
    }
    escaped
}

fn fold_line(calendar: &mut String, line: &str) {
    // iCalendar counts bytes, including the space on a continuation line.
    let mut bytes = 0;
    for ch in line.chars() {
        if bytes + ch.len_utf8() > 75 {
            calendar.push_str("\r\n ");
            bytes = 1;
        }
        calendar.push(ch);
        bytes += ch.len_utf8();
    }
    calendar.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use serenity::{
        all::UserId,
        json::{from_value, json, to_value},
    };

    use super::*;

    fn event() -> Event {
        let starts_at = Utc.with_ymd_and_hms(2027, 3, 14, 6, 30, 0).unwrap();
        Event {
            id: 42,
            guild_id: GuildId::new(1),
            channel_id: ChannelId::new(2),
            message_id: Some(MessageId::new(3)),
            thread_id: Some(ChannelId::new(4)),
            thread_controls_message_id: Some(MessageId::new(5)),
            creator_id: UserId::new(6),
            title: "Games & pizza, 🎲".to_owned(),
            description: Some("Bring dice; \r\nnot cards\\tokens".to_owned()),
            location: Some("Room #2".to_owned()),
            starts_at,
            duration_minutes: Some(90),
            tz: chrono_tz::America::New_York,
            reminder_minutes: None,
            status: EventStatus::Scheduled,
            reminded_at: None,
            archived_at: None,
            created_at: starts_at,
            updated_at: starts_at,
        }
    }

    #[test]
    fn finds_an_event_on_legacy_posts() {
        let mut message = Message::default();
        message.components = from_value(json!([{
            "type": 1,
            "components": [{"type": 2, "style": 3, "custom_id": "rsvp:42:going"}]
        }]))
        .unwrap();
        assert_eq!(event_id_from_post(&message), Some(42));
        assert_eq!(event_id_from_post(&Message::default()), None);
    }

    #[test]
    fn exports_utc_times_across_a_daylight_saving_change() {
        let event = event();
        let link = "https://discord.com/channels/1/2/3";
        let end = event.starts_at + TimeDelta::minutes(90);
        let file = icalendar(&event, end, MessageId::new(3), link);
        for line in [
            "UID:rally-3@rally.invalid",
            "DTSTAMP:20270314T063000Z",
            "DTSTART:20270314T063000Z",
            "DTEND:20270314T080000Z",
            r"SUMMARY:Games & pizza\, 🎲",
            r"DESCRIPTION:Bring dice\; \nnot cards\\tokens",
            "LOCATION:Room #2",
            "URL:https://discord.com/channels/1/2/3",
        ] {
            assert!(file.split("\r\n").any(|actual| actual == line), "{line}");
        }
        assert!(file.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"));
        assert!(file.ends_with("END:VEVENT\r\nEND:VCALENDAR\r\n"));

        let url = url::Url::parse(&google_url(&event, end, link).unwrap()).unwrap();
        let query: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(query["action"], "TEMPLATE");
        assert_eq!(query["text"], event.title);
        assert_eq!(query["location"], "Room #2");
        assert_eq!(query["dates"], "20270314T063000Z/20270314T080000Z");
        assert!(query["details"].ends_with(link));
    }

    #[test]
    fn folds_utf8_without_splitting_characters_and_escapes_newlines() {
        let mut event = event();
        event.description = Some(format!("{}\rBEGIN:VEVENT\0", "🎲".repeat(60)));
        let file = icalendar(&event, event.starts_at, MessageId::new(3), "");
        assert!(file.split("\r\n").all(|line| line.len() <= 75));
        let unfolded = file.replace("\r\n ", "");
        assert!(unfolded.contains(&format!(
            "DESCRIPTION:{}\\nBEGIN:VEVENT\r\n",
            "🎲".repeat(60)
        )));
        assert!(google_url(&event, event.starts_at, "").is_none());
    }

    #[test]
    fn exports_only_from_the_saved_posts_and_uses_a_default_duration() {
        let mut event = event();
        event.duration_minutes = None;
        let reply = |event: &Event, channel, message| {
            to_value(
                export_reply(event, ChannelId::new(channel), MessageId::new(message))
                    .to_slash_initial_response_edit(EditInteractionResponse::new()),
            )
            .unwrap()
        };
        let parent = reply(&event, 2, 3);
        assert_eq!(parent, reply(&event, 4, 5));
        assert_eq!(parent["attachments"][0]["filename"], "rally-event-42.ics");
        assert!(parent["content"].as_str().unwrap().contains("uses 1 hour"));
        assert!(
            parent["components"][0]["components"][0]["url"]
                .as_str()
                .unwrap()
                .contains("20270314T073000Z")
        );
        assert_eq!(reply(&event, 2, 5)["content"], NOT_AN_EVENT);
        assert_eq!(reply(&event, 4, 99)["content"], NOT_AN_EVENT);

        event.status = EventStatus::Cancelled;
        assert_eq!(reply(&event, 2, 3)["content"], "This event is cancelled.");
        event.status = EventStatus::Ended;
        assert_eq!(reply(&event, 2, 3)["content"], "This event has ended.");
    }
}

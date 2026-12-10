use serenity::{
    all::{
        ButtonStyle, CreateActionRow, CreateButton, CreateEmbed, CreateEmbedFooter, CreateMessage,
        ReactionType,
    },
    constants::EMBED_MAX_LENGTH,
};

use crate::{
    db::{Event, EventId, EventStatus, Rsvp, RsvpStatus},
    interactions::ComponentId,
};

const RSVP_LIMIT: usize = 20;
const RSVP_OPTIONS: [(RsvpStatus, &str, &str, ButtonStyle); 3] = [
    (RsvpStatus::Going, "✅", "Going", ButtonStyle::Success),
    (RsvpStatus::Maybe, "❓", "Maybe", ButtonStyle::Primary),
    (RsvpStatus::No, "❌", "Not going", ButtonStyle::Secondary),
];

pub fn event_post(event: &Event, rsvps: &[Rsvp]) -> CreateMessage {
    CreateMessage::new()
        .embed(event_embed(event, rsvps))
        .components(event_buttons(event.id, event.status))
}

pub fn event_embed(event: &Event, rsvps: &[Rsvp]) -> CreateEmbed {
    let title = truncate(&event.title, 256);
    let (footer, color) = match event.status {
        EventStatus::Scheduled => ("Scheduled", 0x57_F2_87_u32),
        EventStatus::Ended => ("Ended", 0x58_65_F2),
        EventStatus::Cancelled => ("Cancelled", 0xED_42_45),
    };
    let timestamp = event.starts_at.timestamp();
    let mut fields = vec![(
        "When".to_owned(),
        format!("<t:{timestamp}:F> (<t:{timestamp}:R>)"),
        false,
    )];
    if let Some(minutes) = event.duration_minutes.filter(|minutes| *minutes > 0) {
        fields.push(("Duration".to_owned(), duration(minutes), false));
    }
    if let Some(location) = &event.location {
        fields.push(("Location".to_owned(), truncate(location, 1024), false));
    }
    fields.push((
        "Created by".to_owned(),
        format!("<@{}>", event.creator_id),
        false,
    ));
    fields.extend(RSVP_OPTIONS.map(|(status, emoji, label, _)| {
        let (count, value) = rsvp_list(rsvps, status);
        (format!("{emoji} {label} ({count})"), value, true)
    }));

    let field_chars: usize = fields
        .iter()
        .map(|(name, value, _)| name.chars().count() + value.chars().count())
        .sum();
    let description_limit = EMBED_MAX_LENGTH
        .saturating_sub(title.chars().count() + footer.len() + field_chars)
        .min(4096);
    let mut embed = CreateEmbed::new()
        .title(title)
        .fields(fields)
        .footer(CreateEmbedFooter::new(footer))
        .color(color);
    if let Some(description) = &event.description {
        embed = embed.description(truncate(description, description_limit));
    }
    embed
}

fn truncate(text: &str, limit: usize) -> String {
    if limit == 0 {
        return String::new();
    }
    let mut chars = text.char_indices();
    if let Some((end, _)) = chars.nth(limit - 1)
        && chars.next().is_some()
    {
        format!("{}…", &text[..end])
    } else {
        text.to_owned()
    }
}

fn duration(minutes: i32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

fn rsvp_list(rsvps: &[Rsvp], status: RsvpStatus) -> (usize, String) {
    let mut users = rsvps.iter().filter(|rsvp| rsvp.status == status);
    let mut lines: Vec<_> = users
        .by_ref()
        .take(RSVP_LIMIT)
        .map(|rsvp| format!("<@{}>", rsvp.user_id))
        .collect();
    let remaining = users.count();
    let count = lines.len() + remaining;
    if remaining > 0 {
        lines.push(format!("+{remaining} more"));
    } else if count == 0 {
        lines.push("-".to_owned());
    }
    (count, lines.join("\n"))
}

#[allow(
    dead_code,
    reason = "Event handlers use this builder after integration."
)]
pub fn event_buttons(event_id: EventId, status: EventStatus) -> Vec<CreateActionRow> {
    let mut buttons: Vec<_> = RSVP_OPTIONS
        .into_iter()
        .map(|(rsvp, emoji, label, style)| {
            button(
                ComponentId::Rsvp(event_id, rsvp),
                emoji,
                label,
                style,
                status != EventStatus::Scheduled,
            )
        })
        .collect();
    buttons.push(button(
        ComponentId::Manage(event_id),
        "⚙️",
        "Manage",
        ButtonStyle::Secondary,
        status == EventStatus::Cancelled,
    ));
    vec![
        CreateActionRow::Buttons(buttons),
        CreateActionRow::Buttons(vec![button(
            ComponentId::Calendar(event_id),
            "📅",
            "Add to calendar",
            ButtonStyle::Secondary,
            status != EventStatus::Scheduled,
        )]),
    ]
}

fn button(
    id: ComponentId,
    emoji: &str,
    label: &str,
    style: ButtonStyle,
    disabled: bool,
) -> CreateButton {
    CreateButton::new(id.to_string())
        .label(label)
        .emoji(ReactionType::Unicode(emoji.to_owned()))
        .style(style)
        .disabled(disabled)
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use serenity::{
        all::{ChannelId, Embed, GuildId, UserId},
        json::{from_value, to_value},
    };

    use super::*;

    fn event() -> Event {
        let starts_at = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        Event {
            id: 42,
            guild_id: GuildId::new(1),
            channel_id: ChannelId::new(2),
            message_id: None,
            thread_id: None,
            thread_controls_message_id: None,
            creator_id: UserId::new(3),
            title: "Raid".to_owned(),
            description: None,
            location: None,
            starts_at,
            duration_minutes: None,
            tz: chrono_tz::UTC,
            reminder_minutes: None,
            status: EventStatus::Scheduled,
            reminded_at: None,
            archived_at: None,
            created_at: starts_at,
            updated_at: starts_at,
        }
    }

    fn embed(event: &Event, rsvps: &[Rsvp]) -> Embed {
        from_value(to_value(event_embed(event, rsvps)).unwrap()).unwrap()
    }

    fn rsvp(event: &Event, user_id: u64, status: RsvpStatus) -> Rsvp {
        Rsvp {
            event_id: event.id,
            user_id: UserId::new(user_id),
            status,
            updated_at: event.starts_at,
        }
    }

    #[test]
    fn renders_required_fields_and_empty_rsvps() {
        let embed = embed(&event(), &[]);
        assert_eq!(embed.title.as_deref(), Some("Raid"));
        assert_eq!(embed.description, None);
        let fields: Vec<_> = embed
            .fields
            .iter()
            .map(|field| (field.name.as_str(), field.value.as_str(), field.inline))
            .collect();
        assert_eq!(
            fields,
            [
                ("When", "<t:1800000000:F> (<t:1800000000:R>)", false),
                ("Created by", "<@3>", false),
                ("✅ Going (0)", "-", true),
                ("❓ Maybe (0)", "-", true),
                ("❌ Not going (0)", "-", true),
            ]
        );
    }

    #[test]
    fn renders_optional_fields_and_duration() {
        for (minutes, expected) in [(180, "3h"), (90, "1h 30m"), (45, "45m")] {
            let mut event = event();
            event.description = Some("Bring a map".to_owned());
            event.location = Some("Town square".to_owned());
            event.duration_minutes = Some(minutes);
            let embed = embed(&event, &[]);
            assert_eq!(embed.description.as_deref(), Some("Bring a map"));
            assert_eq!(embed.fields[1].name, "Duration");
            assert_eq!(embed.fields[1].value, expected);
            assert_eq!(embed.fields[2].name, "Location");
            assert_eq!(embed.fields[2].value, "Town square");
        }
    }

    #[test]
    fn lists_twenty_rsvps_in_input_order_and_counts_the_rest() {
        let event = event();
        let mut rsvps: Vec<_> = (1..=25)
            .rev()
            .map(|id| rsvp(&event, id, RsvpStatus::Going))
            .collect();
        rsvps.insert(1, rsvp(&event, 30, RsvpStatus::Maybe));
        rsvps.insert(2, rsvp(&event, 31, RsvpStatus::No));
        let embed = embed(&event, &rsvps);
        let going = &embed.fields[2];
        assert_eq!(going.name, "✅ Going (25)");
        let expected: Vec<_> = (6..=25).rev().map(|id| format!("<@{id}>")).collect();
        let lines: Vec<_> = going.value.lines().collect();
        assert_eq!(lines.len(), 21);
        assert_eq!(lines[..20], expected);
        assert_eq!(lines[20], "+5 more");
        assert_eq!(embed.fields[3].value, "<@30>");
        assert_eq!(embed.fields[4].value, "<@31>");
    }

    #[test]
    fn applies_text_limits_on_character_boundaries() {
        let mut event = event();
        event.title = "é".repeat(257);
        event.description = Some("é".repeat(4097));
        event.location = Some("é".repeat(1025));
        let embed = embed(&event, &[]);
        assert_eq!(embed.title.unwrap(), format!("{}…", "é".repeat(255)));
        assert_eq!(embed.description.unwrap(), format!("{}…", "é".repeat(4095)));
        assert_eq!(embed.fields[1].value, format!("{}…", "é".repeat(1023)));
    }

    #[test]
    fn reserves_space_for_rsvps_within_the_total_embed_limit() {
        let mut event = event();
        event.title = "a".repeat(256);
        event.description = Some("b".repeat(4096));
        event.location = Some("c".repeat(1024));
        let rsvps: Vec<_> = [RsvpStatus::Going, RsvpStatus::Maybe, RsvpStatus::No]
            .into_iter()
            .flat_map(|status| {
                let event = &event;
                (u64::MAX - 19..=u64::MAX).map(move |id| rsvp(event, id, status))
            })
            .collect();
        let embed = embed(&event, &rsvps);
        let description = embed.description.unwrap();
        let length = embed.title.unwrap().chars().count()
            + description.chars().count()
            + embed.footer.unwrap().text.chars().count()
            + embed
                .fields
                .iter()
                .map(|field| field.name.chars().count() + field.value.chars().count())
                .sum::<usize>();
        assert_eq!(length, EMBED_MAX_LENGTH);
        assert!(description.ends_with('…'));
        assert_eq!(embed.fields[3].value.lines().count(), 20);
    }

    #[test]
    fn uses_distinct_footers_and_colors() {
        let mut colors = std::collections::BTreeSet::new();
        for (status, footer) in [
            (EventStatus::Scheduled, "Scheduled"),
            (EventStatus::Ended, "Ended"),
            (EventStatus::Cancelled, "Cancelled"),
        ] {
            let mut event = event();
            event.status = status;
            let rendered = embed(&event, &[]);
            assert_eq!(rendered.footer.unwrap().text, footer);
            assert!(colors.insert(rendered.colour.unwrap().0));
        }
    }

    #[test]
    fn renders_button_ids_styles_emojis_and_disabled_states() {
        let buttons = [
            ("rsvp:42:going", "Going", "✅", 3),
            ("rsvp:42:maybe", "Maybe", "❓", 1),
            ("rsvp:42:no", "Not going", "❌", 2),
            ("manage:42", "Manage", "⚙️", 2),
        ];
        for (status, disabled) in [
            (EventStatus::Scheduled, [false; 4]),
            (EventStatus::Ended, [true, true, true, false]),
            (EventStatus::Cancelled, [true; 4]),
        ] {
            let rendered = to_value(event_buttons(42, status)).unwrap();
            assert_eq!(rendered.as_array().unwrap().len(), 2);
            let calendar = &rendered[1]["components"][0];
            assert_eq!(calendar["custom_id"], "calendar:42");
            assert_eq!(calendar["label"], "Add to calendar");
            assert_eq!(calendar["disabled"], status != EventStatus::Scheduled);
            let row = &rendered[0];
            assert_eq!(row["type"], 1);
            let components = row["components"].as_array().unwrap();
            assert_eq!(components.len(), buttons.len());
            for ((button, (id, label, emoji, style)), disabled) in
                components.iter().zip(buttons).zip(disabled)
            {
                assert_eq!(button["type"], 2);
                assert_eq!(button["custom_id"], id);
                assert_eq!(button["label"], label);
                assert_eq!(button["emoji"]["name"], emoji);
                assert_eq!(button["style"], style);
                assert_eq!(button["disabled"], disabled);
            }
        }
    }
}

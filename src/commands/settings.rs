use std::str::FromStr;

use anyhow::Context as _;
use chrono_tz::Tz;
use poise::CreateReply;
use serenity::all::{ChannelId, CreateAutocompleteResponse, GuildChannel, Permissions};

use crate::db::settings::{self, GuildSettings, SettingsPatch};
use crate::{CommandContext, Error};

use super::ReminderChoice;

/// Configure the events channel, timezone, and reminder.
#[poise::command(
    slash_command,
    guild_only,
    install_context = "Guild",
    interaction_context = "Guild",
    ephemeral,
    default_member_permissions = "ADMINISTRATOR"
)]
pub async fn settings(
    ctx: CommandContext<'_>,
    #[description = "Text channel for new events"]
    #[channel_types("Text")]
    channel: Option<GuildChannel>,
    #[description = "Default IANA timezone"]
    #[autocomplete = "autocomplete_timezone"]
    timezone: Option<String>,
    #[description = "Default reminder before the event"] reminder: Option<ReminderChoice>,
) -> Result<(), Error> {
    let is_admin = ctx
        .interaction
        .member
        .as_ref()
        .and_then(|member| member.permissions)
        .is_some_and(|p| p.contains(Permissions::ADMINISTRATOR));
    if !is_admin {
        ctx.send(
            CreateReply::default()
                .content("Only admins can change settings.")
                .ephemeral(true),
        )
        .await?;
        return Ok(());
    }

    let patch = match build_patch(
        channel.as_ref().map(|c| c.id),
        timezone.as_deref(),
        reminder,
    ) {
        Ok(patch) => patch,
        Err(message) => {
            ctx.send(CreateReply::default().content(message).ephemeral(true))
                .await?;
            return Ok(());
        }
    };

    let guild_id = ctx.guild_id().context("settings used outside a guild")?;
    let pool = &ctx.data().pool;
    let current = if channel.is_none() && timezone.is_none() && reminder.is_none() {
        settings::get_or_create(pool, guild_id).await?
    } else {
        settings::upsert(pool, guild_id, &patch).await?
    };

    ctx.send(
        CreateReply::default()
            .content(format_settings(&current))
            .ephemeral(true),
    )
    .await?;
    Ok(())
}

/// Build a patch from command options. The error is the user-facing message.
fn build_patch(
    channel: Option<ChannelId>,
    timezone: Option<&str>,
    reminder: Option<ReminderChoice>,
) -> Result<SettingsPatch, String> {
    let default_tz = match timezone {
        Some(name) => Some(Tz::from_str(name).map_err(|_| {
            format!(
                "Unknown timezone: {}",
                name.chars().take(100).collect::<String>()
            )
        })?),
        None => None,
    };
    Ok(SettingsPatch {
        events_channel_id: channel,
        default_tz,
        default_reminder_minutes: reminder.map(ReminderChoice::minutes),
    })
}

fn reminder_label(minutes: Option<i32>) -> String {
    match minutes {
        None => "none".to_string(),
        Some(15) => "15m".to_string(),
        Some(30) => "30m".to_string(),
        Some(60) => "1h".to_string(),
        Some(120) => "2h".to_string(),
        Some(1440) => "1d".to_string(),
        Some(other) => format!("{other}m"),
    }
}

fn format_settings(s: &GuildSettings) -> String {
    let channel = s
        .events_channel_id
        .map_or_else(|| "not set".to_string(), |id| format!("<#{id}>"));
    format!(
        "**Settings**\nEvents channel: {channel}\nTimezone: {}\nReminder: {}",
        s.default_tz.name(),
        reminder_label(s.default_reminder_minutes)
    )
}

/// Prefix matches first, then substring matches, case-insensitive, at most 25.
fn match_timezones(partial: &str) -> Vec<&'static str> {
    let needle = partial.to_lowercase();
    let names = || chrono_tz::TZ_VARIANTS.iter().map(|tz| tz.name());
    let prefix = names().filter(|n| n.to_lowercase().starts_with(&needle));
    let substring = names().filter(|n| {
        let lower = n.to_lowercase();
        !lower.starts_with(&needle) && lower.contains(&needle)
    });
    prefix.chain(substring).take(25).collect()
}

/// Return up to 25 IANA timezone names that match the partial input.
pub async fn autocomplete_timezone(
    ctx: poise::Context<'_, crate::Data, Error>,
    partial: &str,
) -> CreateAutocompleteResponse {
    let _ = ctx;
    let mut response = CreateAutocompleteResponse::new();
    for name in match_timezones(partial) {
        response = response.add_string_choice(name, name);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use serenity::all::GuildId;

    #[test]
    fn lisbon_found_by_substring() {
        assert!(match_timezones("lisbon").contains(&"Europe/Lisbon"));
    }

    #[test]
    fn prefix_matches_come_first_and_case_is_ignored() {
        let found = match_timezones("EUROPE/L");
        assert!(found[0].to_lowercase().starts_with("europe/l"));
        let found = match_timezones("a");
        let first_non_prefix = found
            .iter()
            .position(|n| !n.to_lowercase().starts_with('a'));
        if let Some(i) = first_non_prefix {
            assert!(
                found[i..]
                    .iter()
                    .all(|n| !n.to_lowercase().starts_with('a'))
            );
        }
    }

    #[test]
    fn at_most_25_results() {
        assert_eq!(match_timezones("").len(), 25);
        assert_eq!(match_timezones("a").len(), 25);
    }

    #[test]
    fn patch_from_options() {
        let patch = build_patch(
            Some(ChannelId::new(5)),
            Some("Europe/Lisbon"),
            Some(ReminderChoice::None),
        )
        .unwrap();
        assert_eq!(patch.events_channel_id, Some(ChannelId::new(5)));
        assert_eq!(patch.default_tz, Some(chrono_tz::Europe::Lisbon));
        assert_eq!(patch.default_reminder_minutes, Some(None));

        let patch = build_patch(None, None, Some(ReminderChoice::Hour1)).unwrap();
        assert_eq!(patch.default_reminder_minutes, Some(Some(60)));
        assert!(patch.default_tz.is_none() && patch.events_channel_id.is_none());
    }

    #[test]
    fn invalid_timezone_is_rejected() {
        assert_eq!(
            build_patch(None, Some("Mars/Base"), None).unwrap_err(),
            "Unknown timezone: Mars/Base"
        );
    }

    #[test]
    fn settings_display() {
        let mut s = GuildSettings {
            guild_id: GuildId::new(1),
            events_channel_id: None,
            default_tz: chrono_tz::UTC,
            default_reminder_minutes: None,
            updated_at: Utc::now(),
        };
        let text = format_settings(&s);
        assert!(text.contains("not set") && text.contains("UTC") && text.contains("none"));
        s.events_channel_id = Some(ChannelId::new(42));
        s.default_reminder_minutes = Some(1440);
        let text = format_settings(&s);
        assert!(text.contains("<#42>") && text.contains("1d"));
    }
}

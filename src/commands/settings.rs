#![allow(unused_variables)] // S5 removes this allowance when it implements settings.

use serenity::all::{CreateAutocompleteResponse, GuildChannel};

use crate::{CommandContext, Error};

use super::ReminderChoice;

/// Configure the events channel, timezone, and reminder.
#[poise::command(
    slash_command,
    guild_only,
    ephemeral,
    default_member_permissions = "ADMINISTRATOR",
    required_permissions = "ADMINISTRATOR"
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
    todo!()
}

/// Return up to 25 IANA timezone names that match the partial input.
pub async fn autocomplete_timezone(
    ctx: poise::Context<'_, crate::Data, Error>,
    partial: &str,
) -> CreateAutocompleteResponse {
    todo!()
}

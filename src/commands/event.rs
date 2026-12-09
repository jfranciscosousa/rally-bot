#![allow(dead_code, unused_variables)] // S6 removes these allowances when it implements event creation.

use chrono_tz::Tz;
use serenity::all::{ChannelId, Context, GuildId, ModalInteraction};

use crate::{CommandContext, Data, Error, db::events::EventDetails};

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
#[poise::command(slash_command, guild_only, ephemeral)]
pub async fn event(
    ctx: CommandContext<'_>,
    #[description = "IANA timezone for this event"]
    #[autocomplete = "autocomplete_timezone"]
    timezone: Option<String>,
    #[description = "Reminder before this event"] reminder: Option<ReminderChoice>,
) -> Result<(), Error> {
    todo!()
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
    todo!()
}

/// Parse input into editable event fields. Use now as the time reference.
pub fn parse_event_details(
    input: &EventModal,
    timezone: Tz,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<EventDetails, crate::timeparse::TimeParseError> {
    todo!()
}

#![allow(unused_variables)] // S8 removes this allowance when it implements the event list.

use crate::{CommandContext, Error};

/// List upcoming events with their start times, Going counts, and message links.
#[poise::command(slash_command, guild_only, ephemeral)]
pub async fn events(ctx: CommandContext<'_>) -> Result<(), Error> {
    todo!()
}

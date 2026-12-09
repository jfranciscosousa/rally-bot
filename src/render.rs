#![allow(dead_code, unused_variables)] // S2 removes these allowances when it implements rendering.

use serenity::all::{CreateActionRow, CreateEmbed};

use crate::db::{Event, EventId, EventStatus, Rsvp};

/// Build an event embed with times, creator, state, and up to 20 names per RSVP
/// status. Show "+N more" when a list exceeds 20 names.
pub fn event_embed(event: &Event, rsvps: &[Rsvp]) -> CreateEmbed {
    todo!()
}

/// Build the RSVP and Manage buttons. Disable RSVP buttons after the event
/// ends. Disable all buttons when the event is cancelled.
pub fn event_buttons(event_id: EventId, status: EventStatus) -> Vec<CreateActionRow> {
    todo!()
}

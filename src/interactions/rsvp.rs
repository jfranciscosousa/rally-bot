#![allow(unused_variables)] // S8 removes this allowance when it implements RSVP handling.

use serenity::all::{ComponentInteraction, Context};

use crate::{
    Data, Error,
    db::{EventId, RsvpStatus},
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
    todo!()
}

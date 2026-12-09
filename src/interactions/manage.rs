#![allow(dead_code, unused_variables)] // S9 removes these allowances when it implements event management.

use serenity::all::{ComponentInteraction, Context, Permissions, UserId};

use crate::{Data, Error, db::EventId};

/// Allow the creator or a member with the Administrator permission.
pub fn can_manage(creator: UserId, actor: UserId, permissions: Option<Permissions>) -> bool {
    todo!()
}

/// Check permission and reply with ephemeral Edit and Cancel buttons.
pub async fn handle_manage(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
) -> Result<(), Error> {
    todo!()
}

/// Check permission and reopen the prefilled form. On submission update the
/// event and its embed. If the time changes, post a notice in the thread.
pub async fn handle_edit(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
) -> Result<(), Error> {
    todo!()
}

/// Check permission and cancel the event. Refresh the embed, disable buttons,
/// post a notice, and archive and lock the thread.
pub async fn handle_cancel(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
    event_id: EventId,
) -> Result<(), Error> {
    todo!()
}

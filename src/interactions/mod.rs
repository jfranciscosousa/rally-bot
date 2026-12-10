mod manage;
pub mod retry;
mod rsvp;

use std::fmt;

use serenity::all::{ComponentInteraction, Context, InteractionId};

use crate::{
    Data, Error, calendar,
    db::{EventId, RsvpStatus},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentId {
    Rsvp(EventId, RsvpStatus),
    Manage(EventId),
    Calendar(EventId),
    Edit(EventId),
    Cancel(EventId),
    Retry(InteractionId),
}

impl ComponentId {
    /// Parse Rally's button ID. Return None for invalid or unknown IDs.
    pub fn parse(value: &str) -> Option<Self> {
        let (prefix, rest) = value.split_once(':')?;
        match prefix {
            "rsvp" => {
                let (id, status) = rest.split_once(':')?;
                let status = match status {
                    "going" => RsvpStatus::Going,
                    "maybe" => RsvpStatus::Maybe,
                    "no" => RsvpStatus::No,
                    _ => return None,
                };
                Some(Self::Rsvp(parse_event_id(id)?, status))
            }
            "manage" => Some(Self::Manage(parse_event_id(rest)?)),
            "calendar" => Some(Self::Calendar(parse_event_id(rest)?)),
            "edit" => Some(Self::Edit(parse_event_id(rest)?)),
            "cancel" => Some(Self::Cancel(parse_event_id(rest)?)),
            "retry" => {
                let id = parse_decimal::<u64>(rest).filter(|id| *id != 0)?;
                Some(Self::Retry(InteractionId::new(id)))
            }
            _ => None,
        }
    }
}

impl fmt::Display for ComponentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rsvp(id, status) => {
                let status = match status {
                    RsvpStatus::Going => "going",
                    RsvpStatus::Maybe => "maybe",
                    RsvpStatus::No => "no",
                };
                write!(f, "rsvp:{id}:{status}")
            }
            Self::Manage(id) => write!(f, "manage:{id}"),
            Self::Calendar(id) => write!(f, "calendar:{id}"),
            Self::Edit(id) => write!(f, "edit:{id}"),
            Self::Cancel(id) => write!(f, "cancel:{id}"),
            Self::Retry(id) => write!(f, "retry:{id}"),
        }
    }
}

fn parse_event_id(value: &str) -> Option<EventId> {
    parse_decimal::<EventId>(value).filter(|id| *id > 0)
}

fn parse_decimal<T: std::str::FromStr>(value: &str) -> Option<T> {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// Dispatch a component by its custom ID without a button collector.
pub async fn route(
    ctx: &Context,
    data: &Data,
    interaction: &ComponentInteraction,
) -> Result<(), Error> {
    match ComponentId::parse(&interaction.data.custom_id) {
        Some(ComponentId::Rsvp(id, status)) => {
            rsvp::handle(ctx, data, interaction, id, status).await
        }
        Some(ComponentId::Manage(id)) => manage::handle_manage(ctx, data, interaction, id).await,
        Some(ComponentId::Calendar(id)) => {
            calendar::handle_button(ctx, data, interaction, id).await
        }
        Some(ComponentId::Edit(id)) => manage::handle_edit(ctx, data, interaction, id).await,
        Some(ComponentId::Cancel(id)) => manage::handle_cancel(ctx, data, interaction, id).await,
        Some(ComponentId::Retry(id)) => retry::handle(ctx, data, interaction, id).await,
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_ids_round_trip() {
        let cases = [
            (ComponentId::Rsvp(42, RsvpStatus::Going), "rsvp:42:going"),
            (ComponentId::Rsvp(42, RsvpStatus::Maybe), "rsvp:42:maybe"),
            (ComponentId::Rsvp(42, RsvpStatus::No), "rsvp:42:no"),
            (ComponentId::Manage(42), "manage:42"),
            (ComponentId::Calendar(42), "calendar:42"),
            (ComponentId::Edit(42), "edit:42"),
            (ComponentId::Cancel(i64::MAX), "cancel:9223372036854775807"),
            (
                ComponentId::Retry(InteractionId::new(u64::MAX)),
                "retry:18446744073709551615",
            ),
        ];

        for (id, value) in cases {
            assert_eq!(id.to_string(), value);
            assert_eq!(ComponentId::parse(value), Some(id));
        }
    }

    #[test]
    fn rejects_invalid_and_unknown_component_ids() {
        for value in [
            "",
            "unknown:1",
            "manage",
            "manage:",
            "manage:0",
            "calendar:0",
            "edit:-1",
            "edit:+1",
            "edit: 1",
            "edit:١",
            "cancel:9223372036854775808",
            "cancel:1:extra",
            "rsvp:1",
            "rsvp:1:",
            "rsvp:0:going",
            "rsvp:1:other",
            "rsvp:1:going:extra",
            "retry:0",
            "retry:18446744073709551616",
        ] {
            assert_eq!(ComponentId::parse(value), None, "{value}");
        }
    }
}

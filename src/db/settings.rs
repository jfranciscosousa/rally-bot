use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use serenity::all::{ChannelId, GuildId};
use sqlx::PgPool;

use super::Result;

#[derive(Clone, Debug)]
pub struct GuildSettings {
    pub guild_id: GuildId,
    pub events_channel_id: Option<ChannelId>,
    pub default_tz: Tz,
    pub default_reminder_minutes: Option<i32>,
    pub updated_at: DateTime<Utc>,
}

/// None leaves an option unchanged. For the reminder, Some(None) clears it.
#[derive(Clone, Debug, Default)]
pub struct SettingsPatch {
    pub events_channel_id: Option<ChannelId>,
    pub default_tz: Option<Tz>,
    pub default_reminder_minutes: Option<Option<i32>>,
}

/// Read the settings, or insert a row with schema defaults if it is missing.
pub async fn get_or_create(pool: &PgPool, guild_id: GuildId) -> Result<GuildSettings> {
    todo!()
}

/// Persist only the supplied settings and return the resulting row. Use
/// schema defaults for unset fields on insert.
pub async fn upsert(
    pool: &PgPool,
    guild_id: GuildId,
    patch: &SettingsPatch,
) -> Result<GuildSettings> {
    todo!()
}

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use serenity::all::{ChannelId, GuildId};
use sqlx::PgPool;

use std::str::FromStr;

use super::{DbError, Result, decode_snowflake, encode_snowflake};

#[derive(Clone, Debug)]
// Mirrors the full table row; some columns have no reader yet.
#[allow(dead_code)]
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

struct SettingsRow {
    guild_id: i64,
    events_channel_id: Option<i64>,
    default_tz: String,
    default_reminder_minutes: Option<i32>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<SettingsRow> for GuildSettings {
    type Error = DbError;

    fn try_from(row: SettingsRow) -> Result<Self> {
        Ok(GuildSettings {
            guild_id: GuildId::new(decode_snowflake(row.guild_id)?),
            events_channel_id: row
                .events_channel_id
                .map(|id| decode_snowflake(id).map(ChannelId::new))
                .transpose()?,
            default_tz: Tz::from_str(&row.default_tz)
                .map_err(|_| DbError::InvalidStoredTimezone(row.default_tz))?,
            default_reminder_minutes: row.default_reminder_minutes,
            updated_at: row.updated_at,
        })
    }
}

/// Read the settings, or insert a row with schema defaults if it is missing.
pub async fn get_or_create(pool: &PgPool, guild_id: GuildId) -> Result<GuildSettings> {
    let guild_id = encode_snowflake(guild_id.get())?;
    sqlx::query!(
        "INSERT INTO guild_settings (guild_id) VALUES ($1) ON CONFLICT DO NOTHING",
        guild_id
    )
    .execute(pool)
    .await?;
    let row = sqlx::query_as!(
        SettingsRow,
        "SELECT guild_id, events_channel_id, default_tz, default_reminder_minutes, updated_at
         FROM guild_settings WHERE guild_id = $1",
        guild_id
    )
    .fetch_one(pool)
    .await?;
    row.try_into()
}

/// Persist only the supplied settings and return the resulting row. Use
/// schema defaults for unset fields on insert.
pub async fn upsert(
    pool: &PgPool,
    guild_id: GuildId,
    patch: &SettingsPatch,
) -> Result<GuildSettings> {
    let guild_id = encode_snowflake(guild_id.get())?;
    let channel_id = patch
        .events_channel_id
        .map(|id| encode_snowflake(id.get()))
        .transpose()?;
    let tz = patch.default_tz.map(|tz| tz.name());
    let set_reminder = patch.default_reminder_minutes.is_some();
    let reminder = patch.default_reminder_minutes.flatten();
    let row = sqlx::query_as!(
        SettingsRow,
        r#"INSERT INTO guild_settings AS g
             (guild_id, events_channel_id, default_tz, default_reminder_minutes)
           VALUES ($1, $2, COALESCE($3::text, 'Europe/Lisbon'),
                   CASE WHEN $4::bool THEN $5::int4 ELSE 60 END)
           ON CONFLICT (guild_id) DO UPDATE SET
             events_channel_id = COALESCE($2, g.events_channel_id),
             default_tz = COALESCE($3::text, g.default_tz),
             default_reminder_minutes =
               CASE WHEN $4::bool THEN $5::int4 ELSE g.default_reminder_minutes END,
             updated_at = now()
           RETURNING guild_id, events_channel_id, default_tz,
                     default_reminder_minutes, updated_at"#,
        guild_id,
        channel_id,
        tz,
        set_reminder,
        reminder,
    )
    .fetch_one(pool)
    .await?;
    row.try_into()
}

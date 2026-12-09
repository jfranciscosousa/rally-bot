# S05: /settings

## Goal
Implement the admin-only `/settings` command and the shared timezone autocomplete in `src/commands/settings.rs`.

## Spec
- `default_member_permissions = ADMINISTRATOR` and `required_permissions` are already set. Add a runtime check too: read `ctx.interaction.member` permissions (no cache); if not Administrator, reply ephemeral "Only admins can change settings." and stop.
- Options (all optional): `channel` (text channel), `timezone` (autocomplete over IANA names), `reminder` (`ReminderChoice`; `none` clears it).
- Invalid timezone string (not parseable by `chrono_tz::Tz::from_str`): ephemeral error "Unknown timezone: X". Do not save anything.
- With no options: show the current settings (`db::settings::get_or_create`). With options: `db::settings::upsert` with a `SettingsPatch`, then show the resulting settings.
- Display (ephemeral): events channel as `<#id>` or "not set", timezone, reminder as `15m/30m/1h/2h/1d` or "none".
- `autocomplete_timezone`: match `chrono_tz::TZ_VARIANTS` names case-insensitively. Prefix matches first, then substring matches. Maximum 25 choices. `/event` also uses this function.

## You own
- `src/commands/settings.rs` only. Remove the `#![allow(...)]` line. If `ReminderChoice::minutes` is no longer dead code in non-test builds, you may remove its `#[allow(dead_code)]` in `src/commands/mod.rs` (one-line change; report it).

## Contracts you use (do not change)
```rust
// main.rs
pub type Error = anyhow::Error;
pub type CommandContext<'a> = poise::ApplicationContext<'a, Data, Error>;
pub struct Data { pub pool: PgPool, pub config: Config, pub retry_cache: RetryCache, pub gateway_connected: Arc<AtomicBool> }
// config.rs: pub struct Config { pub discord_token: String, pub database_url: String, pub guild_id: GuildId, pub health_port: u16, pub rust_log: String }
// commands/mod.rs
pub enum ReminderChoice { Minutes15 = 15, Minutes30 = 30, Hour1 = 60, Hours2 = 120, Day1 = 1440, None = 0 } // poise::ChoiceParameter
impl ReminderChoice { pub fn minutes(self) -> Option<i32>; } // None choice -> None
```
```rust
// commands/settings.rs (implement; keep signatures and attributes)
pub async fn settings(ctx: CommandContext<'_>, channel: Option<GuildChannel>, timezone: Option<String>, reminder: Option<ReminderChoice>) -> Result<(), Error>;
pub async fn autocomplete_timezone(ctx: poise::Context<'_, crate::Data, Error>, partial: &str) -> CreateAutocompleteResponse;
// db/settings.rs
pub struct GuildSettings { pub guild_id: GuildId, pub events_channel_id: Option<ChannelId>, pub default_tz: Tz, pub default_reminder_minutes: Option<i32>, pub updated_at: DateTime<Utc> }
#[derive(Default)] pub struct SettingsPatch { pub events_channel_id: Option<ChannelId>, pub default_tz: Option<Tz>, pub default_reminder_minutes: Option<Option<i32>> } // Some(None) clears the reminder
pub async fn get_or_create(pool: &PgPool, guild_id: GuildId) -> Result<GuildSettings>;
pub async fn upsert(pool: &PgPool, guild_id: GuildId, patch: &SettingsPatch) -> Result<GuildSettings>;
```

## Out of scope
- /event (S6).

## Acceptance
- Unit tests for pure helpers: timezone matching (prefix first, case-insensitive, max 25, `lisbon` finds `Europe/Lisbon`), the settings display text, building the patch from options. Extract them as private functions.
- All gates from `AGENTS.md` pass.

## Environment
- Local Postgres (trust auth): `export DATABASE_URL=postgres://postgres@127.0.0.1:5433/rally`. Run `cargo sqlx migrate run` once. If it is down, use the start command in `AGENTS.md`.
- Docker is not installed. There is no Git remote. Commit on your branch. Do not push or merge.
- No Discord token is available. Do not try to run the bot against Discord. Test pure logic with unit tests.
- Read `AGENTS.md` first. Do not read `docs/PLAN.md` or files outside your slice except to look up a contract.

## Report (10 lines maximum)
Branch <name>, head <SHA>, gates <pass/fail>.
Deviations: <none or list>.
Contract change requests: <none or list>.
